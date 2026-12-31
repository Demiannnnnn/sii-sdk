//! Electronic purchase and sales ledger (IECV, LIBRO-01).
//!
//! Provides the data model, XML serialization and digital signing for the Chilean SII
//! Electronic Information of Purchase and Sales Ledgers (*Información Electrónica de
//! Libros de Compra y Venta*, IECV), conforming to schema `LibroCV_v10.xsd` and
//! `docs/md/dte-spec.md` §8.
//!
//! A [`LibroCompraVenta`] encapsulates an `<EnvioLibro>` containing:
//! - [`CaratulaLibro`]: Header metadata (tax period, issuer RUT, sender RUT, operation kind).
//! - [`TotalesPeriodo`]: Optional summary totals per document type (`ResumenPeriodo`).
//! - [`DetalleLibro`]: Detailed per-document lines (`Detalle`), of electronic or paper documents ([`TipoDocLibro`]).
//! - Purchase ledgers also carry non-recoverable IVA ([`IvaNoRecuperable`]), shared-use IVA with its
//!   [`FactorProporcionalidad`] and withheld or additional taxes ([`OtroImpuesto`]) (LIBRO-02).
//! - `TmstFirma`: Timestamp from the injected [`Clock`].
//!
//! The document is signed using enveloped `XMLDSig` over the `<EnvioLibro ID="...">`
//! element, with the signature placed right before the closing `</LibroCompraVenta>` tag.

use crate::codes::TipoDte;
use crate::dte::{Dte, DteTimbrado, format_date, parse_date};
use crate::error::Error;
use crate::signature::{Certificate, SignatureOptions, Signer, sign_targeting_before};
use crate::types::{Clock, Monto, Rut, format_timestamp};
use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;

/// Operation type (`TipoOperacion` in SII IECV schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TipoOperacion {
    /// Purchase ledger (`COMPRA`).
    Compra,
    /// Sales ledger (`VENTA`).
    Venta,
}

impl TipoOperacion {
    /// Returns the exact SII XML representation (`COMPRA` or `VENTA`).
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Compra => "COMPRA",
            Self::Venta => "VENTA",
        }
    }
}

impl fmt::Display for TipoOperacion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Ledger classification (`TipoLibro` in SII IECV schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TipoLibro {
    /// Standard monthly ledger (`MENSUAL`).
    #[default]
    Mensual,
    /// Special ledger (`ESPECIAL`).
    Especial,
    /// Rectifying ledger (`RECTIFICA`).
    Rectifica,
}

impl TipoLibro {
    /// Returns the exact SII XML representation (`MENSUAL`, `ESPECIAL`, or `RECTIFICA`).
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Mensual => "MENSUAL",
            Self::Especial => "ESPECIAL",
            Self::Rectifica => "RECTIFICA",
        }
    }
}

impl fmt::Display for TipoLibro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Submission kind (`TipoEnvio` in SII IECV schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TipoEnvio {
    /// Complete period submission (`TOTAL`).
    #[default]
    Total,
    /// Partial period submission (`PARCIAL`).
    Parcial,
    /// Final period submission (`FINAL`).
    Final,
    /// Adjustment submission (`AJUSTE`).
    Ajuste,
}

impl TipoEnvio {
    /// Returns the exact SII XML representation (`TOTAL`, `PARCIAL`, `FINAL`, or `AJUSTE`).
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Total => "TOTAL",
            Self::Parcial => "PARCIAL",
            Self::Final => "FINAL",
            Self::Ajuste => "AJUSTE",
        }
    }
}

impl fmt::Display for TipoEnvio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Document types the ledger format accepts in a detail row (`formato_iecv.pdf` §4.1 and §4.2).
const CODIGOS_LIBRO: [u16; 28] = [
    29, 30, 32, 33, 34, 40, 43, 45, 46, 55, 56, 60, 61, 101, 102, 103, 104, 106, 108, 109, 110,
    111, 112, 901, 902, 903, 911, 914,
];

/// Document types that only exist in the summary: the month's boletas and tickets.
const CODIGOS_SOLO_RESUMEN: [u16; 9] = [35, 38, 39, 41, 105, 919, 920, 922, 924];

/// Document type in a ledger (`TpoDoc`). Unlike [`TipoDte`], it includes paper documents, such as a
/// paper invoice (30) or credit note (60).
///
/// With `serde` it reads and writes the [`TipoDte`] name when there is one, and the SII code otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(try_from = "TipoDocLibroHelper", into = "TipoDocLibroHelper")
)]
pub struct TipoDocLibro(u16);

impl TipoDocLibro {
    /// Creates a document type from its SII code.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] if the ledger format has no such code.
    pub fn new(code: u16) -> Result<Self, Error> {
        if CODIGOS_LIBRO.contains(&code) || CODIGOS_SOLO_RESUMEN.contains(&code) {
            Ok(Self(code))
        } else {
            Err(Error::DteValidation(format!(
                "document type {code} does not exist in purchase and sales ledgers"
            )))
        }
    }

    /// Returns the SII code.
    #[must_use]
    pub const fn code(&self) -> u16 {
        self.0
    }
}

impl From<TipoDte> for TipoDocLibro {
    fn from(tipo: TipoDte) -> Self {
        Self(tipo.code())
    }
}

impl PartialEq<TipoDte> for TipoDocLibro {
    fn eq(&self, other: &TipoDte) -> bool {
        self.0 == other.code()
    }
}

impl fmt::Display for TipoDocLibro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum TipoDocLibroHelper {
    Dte(TipoDte),
    Codigo(u16),
}

#[cfg(feature = "serde")]
impl TryFrom<TipoDocLibroHelper> for TipoDocLibro {
    type Error = Error;

    fn try_from(helper: TipoDocLibroHelper) -> Result<Self, Error> {
        match helper {
            TipoDocLibroHelper::Dte(tipo) => Ok(tipo.into()),
            TipoDocLibroHelper::Codigo(code) => Self::new(code),
        }
    }
}

#[cfg(feature = "serde")]
impl From<TipoDocLibro> for TipoDocLibroHelper {
    fn from(tipo: TipoDocLibro) -> Self {
        TipoDte::try_from(tipo.0).map_or(Self::Codigo(tipo.0), Self::Dte)
    }
}

/// Why the IVA of a purchase gives no credit (`CodIVANoRec`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum CodIvaNoRec {
    /// Bought to generate untaxed or exempt operations.
    OperacionesNoGravadas = 1,
    /// Supplier invoice registered out of time.
    FueraDePlazo = 2,
    /// Rejected expense.
    GastoRechazado = 3,
    /// Free delivery received (prize, bonus).
    EntregaGratuita = 4,
    /// Any other reason.
    Otro = 9,
}

impl CodIvaNoRec {
    /// Returns the SII code.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

impl TryFrom<u8> for CodIvaNoRec {
    type Error = Error;

    fn try_from(code: u8) -> Result<Self, Error> {
        match code {
            1 => Ok(Self::OperacionesNoGravadas),
            2 => Ok(Self::FueraDePlazo),
            3 => Ok(Self::GastoRechazado),
            4 => Ok(Self::EntregaGratuita),
            9 => Ok(Self::Otro),
            other => Err(Error::DteValidation(format!(
                "invalid non-recoverable IVA code: {other} (expected 1, 2, 3, 4 or 9)"
            ))),
        }
    }
}

/// Non-recoverable IVA of a purchase (`IVANoRec`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IvaNoRecuperable {
    /// Reason (`CodIVANoRec`).
    pub codigo: CodIvaNoRec,
    /// Amount (`MntIVANoRec`).
    pub monto: Monto,
}

/// Withheld or additional tax of a document (`OtrosImp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OtroImpuesto {
    /// Tax code (`CodImp`), such as [`OtroImpuesto::IVA_RETENIDO_TOTAL`].
    pub codigo: u16,
    /// Rate as a whole percentage (`TasaImp`).
    pub tasa: Option<u32>,
    /// Amount (`MntImp`).
    pub monto: Monto,
}

impl OtroImpuesto {
    /// Code of the IVA the buyer withholds in full in a purchase invoice.
    pub const IVA_RETENIDO_TOTAL: u16 = 15;

    /// IVA withheld in full: the buyer pays it to the SII, and it is not part of the total.
    #[must_use]
    pub const fn iva_retenido_total(tasa: u32, monto: Monto) -> Self {
        Self {
            codigo: Self::IVA_RETENIDO_TOTAL,
            tasa: Some(tasa),
            monto,
        }
    }
}

/// Share of the shared-use IVA that gives credit in a period (`FctProp`), between 0 and 1 with up to
/// four decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "String", into = "String"))]
pub struct FactorProporcionalidad(u16);

impl FactorProporcionalidad {
    const UNIDAD: u16 = 10_000;

    /// Parses `0.60`, `0`, `1` or `0,6`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] if it is not a number between 0 and 1 with up to four decimals.
    pub fn parse(s: &str) -> Result<Self, Error> {
        let invalid = || {
            Error::DteValidation(format!(
                "invalid proportionality factor: {s} (expected 0 to 1, up to 4 decimals)"
            ))
        };
        let text = s.trim().replace(',', ".");
        let (whole, decimals) = text.split_once('.').unwrap_or((text.as_str(), "0"));
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || !digits(decimals) || decimals.len() > 4 {
            return Err(invalid());
        }
        let units: u16 = match whole.trim_start_matches('0') {
            "" => 0,
            "1" => Self::UNIDAD,
            _ => return Err(invalid()),
        };
        let fraction: u16 = format!("{decimals:0<4}").parse().map_err(|_| invalid())?;
        match units.checked_add(fraction) {
            Some(value) if value <= Self::UNIDAD => Ok(Self(value)),
            _ => Err(invalid()),
        }
    }

    /// Credit of a shared-use IVA amount, rounded to the nearest peso (half up).
    ///
    /// The SII does not say how to round; its own guide shows figures that fit both rounding and
    /// truncating.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidMonto`] if the product overflows.
    pub fn aplicar(self, iva: Monto) -> Result<Monto, Error> {
        let half = Monto::from_pesos(i64::from(Self::UNIDAD / 2));
        let scaled = iva.mul_scalar(i64::from(self.0))?.add_monto(half)?;
        scaled
            .checked_div(i64::from(Self::UNIDAD))
            .ok_or_else(|| Error::DteValidation("shared-use IVA credit overflow".into()))
    }
}

impl fmt::Display for FactorProporcionalidad {
    /// Only the significant decimals, as the format asks: `0.6`, `1`, `0`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = self.0 / Self::UNIDAD;
        let fraction = self.0 % Self::UNIDAD;
        if fraction == 0 {
            return write!(f, "{whole}");
        }
        let decimals = format!("{fraction:04}");
        write!(f, "{whole}.{}", decimals.trim_end_matches('0'))
    }
}

impl TryFrom<String> for FactorProporcionalidad {
    type Error = Error;

    fn try_from(s: String) -> Result<Self, Error> {
        Self::parse(&s)
    }
}

impl From<FactorProporcionalidad> for String {
    fn from(factor: FactorProporcionalidad) -> Self {
        factor.to_string()
    }
}

/// Tax period (`PeriodoTributario` in SII schema) formatted as `YYYY-MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PeriodoTributario {
    year: i32,
    month: u8,
}

impl PeriodoTributario {
    /// Creates a new `PeriodoTributario`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] if `year` is outside 2000..=2099 or `month` is outside 1..=12.
    pub fn new(year: i32, month: u8) -> Result<Self, Error> {
        if !(2000..=2099).contains(&year) {
            return Err(Error::DteValidation(format!(
                "invalid year in tax period: {year} (expected 2000..=2099)"
            )));
        }
        if !(1..=12).contains(&month) {
            return Err(Error::DteValidation(format!(
                "invalid month in tax period: {month} (expected 1..=12)"
            )));
        }
        Ok(Self { year, month })
    }

    /// Parses a `YYYY-MM` string into a `PeriodoTributario`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] if format is invalid or values are out of range.
    pub fn parse(s: &str) -> Result<Self, Error> {
        let trimmed = s.trim();
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() != 2 {
            return Err(Error::DteValidation(format!(
                "expected YYYY-MM format, got: {trimmed}"
            )));
        }
        let year_str = parts
            .first()
            .ok_or_else(|| Error::DteValidation("missing year in period".into()))?;
        let month_str = parts
            .get(1)
            .ok_or_else(|| Error::DteValidation("missing month in period".into()))?;

        let year: i32 = year_str
            .parse()
            .map_err(|e| Error::DteValidation(format!("invalid year: {e}")))?;
        let month: u8 = month_str
            .parse()
            .map_err(|e| Error::DteValidation(format!("invalid month: {e}")))?;

        Self::new(year, month)
    }

    /// Returns the year component.
    #[must_use]
    pub const fn year(&self) -> i32 {
        self.year
    }

    /// Returns the month component (1..=12).
    #[must_use]
    pub const fn month(&self) -> u8 {
        self.month
    }

    /// Formats the period compactly as `YYYYMM`.
    #[must_use]
    pub fn to_compact_str(&self) -> String {
        format!("{:04}{:02}", self.year, self.month)
    }
}

impl fmt::Display for PeriodoTributario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
struct CaratulaLibroHelper {
    rut_emisor_libro: Rut,
    rut_envia: Rut,
    periodo_tributario: PeriodoTributario,
    fch_resol: String,
    nro_resol: u32,
    tipo_operacion: TipoOperacion,
    tipo_libro: TipoLibro,
    tipo_envio: TipoEnvio,
    folio_notificacion: Option<u64>,
}

/// Cover metadata (`Caratula` in SII IECV schema).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaratulaLibro {
    /// Tax ID of the taxpayer to whom this ledger belongs (`RutEmisorLibro`).
    pub rut_emisor_libro: Rut,
    /// Tax ID of the person/entity submitting the file (`RutEnvia`).
    pub rut_envia: Rut,
    /// Tax period of the ledger (`PeriodoTributario`).
    pub periodo_tributario: PeriodoTributario,
    /// Date of the SII resolution authorizing electronic documents (`FchResol`).
    pub fch_resol: time::Date,
    /// Resolution number (`NroResol`, 0 for certification).
    pub nro_resol: u32,
    /// Operation kind (`TipoOperacion`: purchase or sales).
    pub tipo_operacion: TipoOperacion,
    /// Ledger kind (`TipoLibro`: monthly, special, rectifying).
    pub tipo_libro: TipoLibro,
    /// Submission kind (`TipoEnvio`: total, partial, etc.).
    pub tipo_envio: TipoEnvio,
    /// Optional notification folio (`FolioNotificacion`).
    pub folio_notificacion: Option<u64>,
}

impl CaratulaLibro {
    /// Creates a new `CaratulaLibro` with default [`TipoLibro::Mensual`] and [`TipoEnvio::Total`].
    #[must_use]
    pub fn new(
        rut_emisor_libro: Rut,
        rut_envia: Rut,
        periodo_tributario: PeriodoTributario,
        fch_resol: time::Date,
        nro_resol: u32,
        tipo_operacion: TipoOperacion,
    ) -> Self {
        Self {
            rut_emisor_libro,
            rut_envia,
            periodo_tributario,
            fch_resol,
            nro_resol,
            tipo_operacion,
            tipo_libro: TipoLibro::default(),
            tipo_envio: TipoEnvio::default(),
            folio_notificacion: None,
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for CaratulaLibro {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let helper = CaratulaLibroHelper {
            rut_emisor_libro: self.rut_emisor_libro,
            rut_envia: self.rut_envia,
            periodo_tributario: self.periodo_tributario,
            fch_resol: format_date(&self.fch_resol),
            nro_resol: self.nro_resol,
            tipo_operacion: self.tipo_operacion,
            tipo_libro: self.tipo_libro,
            tipo_envio: self.tipo_envio,
            folio_notificacion: self.folio_notificacion,
        };
        helper.serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for CaratulaLibro {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let helper = CaratulaLibroHelper::deserialize(deserializer)?;
        let fch_resol = parse_date(&helper.fch_resol).map_err(serde::de::Error::custom)?;
        Ok(Self {
            rut_emisor_libro: helper.rut_emisor_libro,
            rut_envia: helper.rut_envia,
            periodo_tributario: helper.periodo_tributario,
            fch_resol,
            nro_resol: helper.nro_resol,
            tipo_operacion: helper.tipo_operacion,
            tipo_libro: helper.tipo_libro,
            tipo_envio: helper.tipo_envio,
            folio_notificacion: helper.folio_notificacion,
        })
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
struct DetalleLibroHelper {
    tipo_doc: TipoDocLibro,
    nro_doc: u64,
    anulado: bool,
    tasa_imp: Option<u32>,
    fch_doc: Option<String>,
    rut_doc: Option<Rut>,
    rzn_soc: Option<String>,
    mnt_exe: Option<Monto>,
    mnt_neto: Option<Monto>,
    mnt_iva: Option<Monto>,
    #[serde(default)]
    iva_no_rec: Vec<IvaNoRecuperable>,
    iva_uso_comun: Option<Monto>,
    #[serde(default)]
    otros_imp: Vec<OtroImpuesto>,
    mnt_total: Option<Monto>,
}

/// Single document record within a purchase or sales ledger (`Detalle` in SII schema).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetalleLibro {
    /// Document type code (`TpoDoc`).
    pub tipo_doc: TipoDocLibro,
    /// Document folio / identifier (`NroDoc`).
    pub nro_doc: u64,
    /// Whether the document is annulled (`Anulado = A`).
    pub anulado: bool,
    /// Optional tax rate percentage (`TasaImp`, e.g. 19 for 19%).
    pub tasa_imp: Option<u32>,
    /// Document issue date (`FchDoc`).
    pub fch_doc: Option<time::Date>,
    /// Counterparty tax ID (`RUTDoc`: buyer in sales, supplier in purchases).
    pub rut_doc: Option<Rut>,
    /// Counterparty legal name (`RznSoc`).
    pub rzn_soc: Option<String>,
    /// Exempt amount (`MntExe`).
    pub mnt_exe: Option<Monto>,
    /// Net amount subject to IVA (`MntNeto`).
    pub mnt_neto: Option<Monto>,
    /// Value-added tax amount (`MntIVA`). In a purchase, only the IVA that gives credit: the rest goes
    /// in `iva_no_rec` or `iva_uso_comun`.
    pub mnt_iva: Option<Monto>,
    /// IVA of a purchase that gives no credit, by reason (`IVANoRec`, up to 5).
    pub iva_no_rec: Vec<IvaNoRecuperable>,
    /// IVA of a purchase used for both taxed and exempt sales (`IVAUsoComun`).
    pub iva_uso_comun: Option<Monto>,
    /// Withheld or additional taxes (`OtrosImp`, up to 20).
    pub otros_imp: Vec<OtroImpuesto>,
    /// Total document amount (`MntTotal`).
    pub mnt_total: Option<Monto>,
}

impl DetalleLibro {
    /// Creates a new document detail with required fields.
    #[must_use]
    pub fn new(tipo_doc: impl Into<TipoDocLibro>, nro_doc: u64) -> Self {
        Self {
            tipo_doc: tipo_doc.into(),
            nro_doc,
            anulado: false,
            tasa_imp: None,
            fch_doc: None,
            rut_doc: None,
            rzn_soc: None,
            mnt_exe: None,
            mnt_neto: None,
            mnt_iva: None,
            iva_no_rec: Vec::new(),
            iva_uso_comun: None,
            otros_imp: Vec::new(),
            mnt_total: None,
        }
    }

    /// Constructs a `DetalleLibro` from an existing [`Dte`].
    ///
    /// Automatically extracts counterparty information (receptor for sales, issuer for purchases),
    /// issue date, and financial amounts. The counterparty name is cut at the 50 characters the ledger
    /// allows, half of what a DTE does.
    #[must_use]
    pub fn from_dte(dte: &Dte, operacion: TipoOperacion) -> Self {
        let (rut, rzn) = match operacion {
            TipoOperacion::Venta => (
                Some(dte.encabezado.receptor.rut_recep),
                Some(recortar(&dte.encabezado.receptor.rzn_soc_recep)),
            ),
            TipoOperacion::Compra => (
                Some(dte.encabezado.emisor.rut_emisor),
                Some(recortar(&dte.encabezado.emisor.rzn_soc)),
            ),
        };

        Self {
            tipo_doc: dte.encabezado.id_doc.tipo_dte.into(),
            nro_doc: dte.encabezado.id_doc.folio,
            anulado: false,
            tasa_imp: dte.encabezado.totales.tasa_iva,
            fch_doc: Some(dte.encabezado.id_doc.fch_emis),
            rut_doc: rut,
            rzn_soc: rzn,
            mnt_exe: dte.encabezado.totales.mnt_exe,
            mnt_neto: dte.encabezado.totales.mnt_neto,
            mnt_iva: dte.encabezado.totales.iva,
            iva_no_rec: Vec::new(),
            iva_uso_comun: None,
            otros_imp: Vec::new(),
            mnt_total: Some(dte.encabezado.totales.mnt_total),
        }
    }

    /// Sets whether the document is annulled (`<Anulado>A</Anulado>`).
    #[must_use]
    pub fn anulado(mut self, anulado: bool) -> Self {
        self.anulado = anulado;
        self
    }

    /// Sets the tax rate percentage.
    #[must_use]
    pub fn tasa_imp(mut self, tasa: u32) -> Self {
        self.tasa_imp = Some(tasa);
        self
    }

    /// Sets the document date.
    #[must_use]
    pub fn fch_doc(mut self, date: time::Date) -> Self {
        self.fch_doc = Some(date);
        self
    }

    /// Parses and sets the document date from a `YYYY-MM-DD` string.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDate`] if the date string is malformed.
    pub fn fch_doc_str(mut self, s: &str) -> Result<Self, Error> {
        self.fch_doc = Some(parse_date(s)?);
        Ok(self)
    }

    /// Sets the counterparty RUT.
    #[must_use]
    pub fn rut_doc(mut self, rut: Rut) -> Self {
        self.rut_doc = Some(rut);
        self
    }

    /// Sets the counterparty legal name.
    #[must_use]
    pub fn rzn_soc(mut self, rzn: impl Into<String>) -> Self {
        self.rzn_soc = Some(rzn.into());
        self
    }

    /// Sets the exempt amount.
    #[must_use]
    pub fn mnt_exe(mut self, m: Monto) -> Self {
        self.mnt_exe = Some(m);
        self
    }

    /// Sets the net amount subject to IVA.
    #[must_use]
    pub fn mnt_neto(mut self, m: Monto) -> Self {
        self.mnt_neto = Some(m);
        self
    }

    /// Sets the IVA amount.
    #[must_use]
    pub fn mnt_iva(mut self, m: Monto) -> Self {
        self.mnt_iva = Some(m);
        self
    }

    /// Adds IVA that gives no credit. That amount must not be in [`Self::mnt_iva`].
    #[must_use]
    pub fn iva_no_recuperable(mut self, codigo: CodIvaNoRec, monto: Monto) -> Self {
        self.iva_no_rec.push(IvaNoRecuperable { codigo, monto });
        self
    }

    /// Sets the shared-use IVA. That amount must not be in [`Self::mnt_iva`].
    #[must_use]
    pub fn iva_uso_comun(mut self, m: Monto) -> Self {
        self.iva_uso_comun = Some(m);
        self
    }

    /// Adds a withheld or additional tax.
    #[must_use]
    pub fn otro_impuesto(mut self, impuesto: OtroImpuesto) -> Self {
        self.otros_imp.push(impuesto);
        self
    }

    /// Sets the explicit total amount.
    #[must_use]
    pub fn mnt_total(mut self, m: Monto) -> Self {
        self.mnt_total = Some(m);
        self
    }

    /// Returns the effective total amount. If `mnt_total` was not set, adds the net, the exempt amount and
    /// every kind of IVA, and subtracts the IVA withheld in full.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidMonto`] if calculating total overflows, and [`Error::DteValidation`] if
    /// there is another tax: only the document says whether it adds or subtracts, so set `mnt_total`.
    pub fn mnt_total_efectivo(&self) -> Result<Monto, Error> {
        if let Some(total) = self.mnt_total {
            return Ok(total);
        }
        let mut total = Monto::ZERO;
        if let Some(neto) = self.mnt_neto {
            total = total.add_monto(neto)?;
        }
        if let Some(iva) = self.mnt_iva {
            total = total.add_monto(iva)?;
        }
        if let Some(exe) = self.mnt_exe {
            total = total.add_monto(exe)?;
        }
        if let Some(comun) = self.iva_uso_comun {
            total = total.add_monto(comun)?;
        }
        for iva in &self.iva_no_rec {
            total = total.add_monto(iva.monto)?;
        }
        for impuesto in &self.otros_imp {
            if impuesto.codigo != OtroImpuesto::IVA_RETENIDO_TOTAL {
                return Err(Error::DteValidation(format!(
                    "document {} with tax {} needs an explicit total",
                    self.nro_doc, impuesto.codigo
                )));
            }
            total = total.sub_monto(impuesto.monto)?;
        }
        Ok(total)
    }

    /// Checks the limits of the format that the compiler cannot.
    fn validar(&self) -> Result<(), Error> {
        let problem = if !CODIGOS_LIBRO.contains(&self.tipo_doc.code()) {
            Some("its type has no detail in a ledger")
        } else if self
            .rzn_soc
            .as_ref()
            .is_some_and(|r| r.chars().count() > MAX_RZN_SOC)
        {
            Some("the name has more than 50 characters")
        } else if self.iva_no_rec.len() > 5 {
            Some("more than 5 kinds of non-recoverable IVA")
        } else if self.otros_imp.len() > 20 {
            Some("more than 20 other taxes")
        } else {
            None
        };
        match problem {
            Some(problem) => Err(Error::DteValidation(format!(
                "ledger document {}-{}: {problem}",
                self.tipo_doc, self.nro_doc
            ))),
            None => Ok(()),
        }
    }
}

/// Characters allowed in `RznSoc`.
const MAX_RZN_SOC: usize = 50;

fn recortar(name: &str) -> String {
    let cut: String = name.chars().take(MAX_RZN_SOC).collect();
    cut.trim_end().to_owned()
}

#[cfg(feature = "serde")]
impl serde::Serialize for DetalleLibro {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let helper = DetalleLibroHelper {
            tipo_doc: self.tipo_doc,
            nro_doc: self.nro_doc,
            anulado: self.anulado,
            tasa_imp: self.tasa_imp,
            fch_doc: self.fch_doc.as_ref().map(format_date),
            rut_doc: self.rut_doc,
            rzn_soc: self.rzn_soc.clone(),
            mnt_exe: self.mnt_exe,
            mnt_neto: self.mnt_neto,
            mnt_iva: self.mnt_iva,
            iva_no_rec: self.iva_no_rec.clone(),
            iva_uso_comun: self.iva_uso_comun,
            otros_imp: self.otros_imp.clone(),
            mnt_total: self.mnt_total,
        };
        helper.serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for DetalleLibro {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let helper = DetalleLibroHelper::deserialize(deserializer)?;
        let fch_doc = match helper.fch_doc {
            Some(s) => Some(parse_date(&s).map_err(serde::de::Error::custom)?),
            None => None,
        };
        Ok(Self {
            tipo_doc: helper.tipo_doc,
            nro_doc: helper.nro_doc,
            anulado: helper.anulado,
            tasa_imp: helper.tasa_imp,
            fch_doc,
            rut_doc: helper.rut_doc,
            rzn_soc: helper.rzn_soc,
            mnt_exe: helper.mnt_exe,
            mnt_neto: helper.mnt_neto,
            mnt_iva: helper.mnt_iva,
            iva_no_rec: helper.iva_no_rec,
            iva_uso_comun: helper.iva_uso_comun,
            otros_imp: helper.otros_imp,
            mnt_total: helper.mnt_total,
        })
    }
}

/// Non-recoverable IVA of a document type in a period (`TotIVANoRec`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TotalIvaNoRec {
    /// Reason (`CodIVANoRec`).
    pub codigo: CodIvaNoRec,
    /// Documents with it (`TotOpIVANoRec`).
    pub operaciones: u32,
    /// Amount (`TotMntIVANoRec`).
    pub monto: Monto,
}

/// Withheld or additional tax of a document type in a period (`TotOtrosImp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TotalOtroImpuesto {
    /// Tax code (`CodImp`).
    pub codigo: u16,
    /// Amount (`TotMntImp`).
    pub monto: Monto,
}

/// Shared-use IVA of a document type in a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TotalUsoComun {
    /// Documents with it (`TotOpIVAUsoComun`).
    pub operaciones: u32,
    /// Amount (`TotIVAUsoComun`).
    pub iva: Monto,
    /// Factor of the period (`FctProp`).
    pub factor: FactorProporcionalidad,
    /// Part that gives credit (`TotCredIVAUsoComun`).
    pub credito: Monto,
}

/// Summary totals for a single document type within a tax period (`TotalesPeriodo` in SII schema).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TotalesPeriodo {
    /// Document type summarized (`TpoDoc`).
    pub tpo_doc: TipoDocLibro,
    /// Total count of documents of this type (`TotDoc`).
    pub tot_doc: u32,
    /// Count of annulled documents (`TotAnulado`).
    pub tot_anulado: Option<u32>,
    /// Total exempt amount (`TotMntExe`).
    pub tot_mnt_exe: Monto,
    /// Total net amount (`TotMntNeto`).
    pub tot_mnt_neto: Monto,
    /// Total IVA amount (`TotMntIVA`).
    pub tot_mnt_iva: Monto,
    /// Non-recoverable IVA by reason.
    #[cfg_attr(feature = "serde", serde(default))]
    pub tot_iva_no_rec: Vec<TotalIvaNoRec>,
    /// Shared-use IVA.
    #[cfg_attr(feature = "serde", serde(default))]
    pub tot_iva_uso_comun: Option<TotalUsoComun>,
    /// Withheld or additional taxes by code.
    #[cfg_attr(feature = "serde", serde(default))]
    pub tot_otros_imp: Vec<TotalOtroImpuesto>,
    /// Total amount (`TotMntTotal`).
    pub tot_mnt_total: Monto,
}

impl TotalesPeriodo {
    /// Creates a new `TotalesPeriodo` initialized to zero amounts.
    #[must_use]
    pub fn new(tpo_doc: impl Into<TipoDocLibro>, tot_doc: u32) -> Self {
        Self {
            tpo_doc: tpo_doc.into(),
            tot_doc,
            tot_anulado: None,
            tot_mnt_exe: Monto::ZERO,
            tot_mnt_neto: Monto::ZERO,
            tot_mnt_iva: Monto::ZERO,
            tot_iva_no_rec: Vec::new(),
            tot_iva_uso_comun: None,
            tot_otros_imp: Vec::new(),
            tot_mnt_total: Monto::ZERO,
        }
    }

    /// Sets the count of annulled documents.
    #[must_use]
    pub fn tot_anulado(mut self, n: u32) -> Self {
        self.tot_anulado = Some(n);
        self
    }

    /// Sets total exempt amount.
    #[must_use]
    pub fn tot_mnt_exe(mut self, m: Monto) -> Self {
        self.tot_mnt_exe = m;
        self
    }

    /// Sets total net amount.
    #[must_use]
    pub fn tot_mnt_neto(mut self, m: Monto) -> Self {
        self.tot_mnt_neto = m;
        self
    }

    /// Sets total IVA amount.
    #[must_use]
    pub fn tot_mnt_iva(mut self, m: Monto) -> Self {
        self.tot_mnt_iva = m;
        self
    }

    /// Sets total amount.
    #[must_use]
    pub fn tot_mnt_total(mut self, m: Monto) -> Self {
        self.tot_mnt_total = m;
        self
    }
}

/// Accumulator used internally to aggregate totals per document type.
struct TotalesAccumulator {
    tipo: TipoDocLibro,
    tot_doc: u32,
    tot_anulado: u32,
    tot_mnt_exe: Monto,
    tot_mnt_neto: Monto,
    tot_mnt_iva: Monto,
    iva_no_rec: BTreeMap<CodIvaNoRec, (u32, Monto)>,
    iva_uso_comun: Option<(u32, Monto)>,
    otros_imp: BTreeMap<u16, Monto>,
    tot_mnt_total: Monto,
}

/// Adds one document to a count and its amount.
fn acumular((count, amount): (u32, Monto), monto: Monto) -> Result<(u32, Monto), Error> {
    let count = count
        .checked_add(1)
        .ok_or_else(|| Error::DteValidation("operation count overflow".into()))?;
    Ok((count, amount.add_monto(monto)?))
}

impl TotalesAccumulator {
    fn new(tipo: TipoDocLibro) -> Self {
        Self {
            tipo,
            tot_doc: 0,
            tot_anulado: 0,
            tot_mnt_exe: Monto::ZERO,
            tot_mnt_neto: Monto::ZERO,
            tot_mnt_iva: Monto::ZERO,
            iva_no_rec: BTreeMap::new(),
            iva_uso_comun: None,
            otros_imp: BTreeMap::new(),
            tot_mnt_total: Monto::ZERO,
        }
    }

    fn add_document(&mut self, doc: &DetalleLibro) -> Result<(), Error> {
        self.tot_doc = self
            .tot_doc
            .checked_add(1)
            .ok_or_else(|| Error::DteValidation("tot_doc overflow".into()))?;

        if doc.anulado {
            self.tot_anulado = self
                .tot_anulado
                .checked_add(1)
                .ok_or_else(|| Error::DteValidation("tot_anulado overflow".into()))?;
            return Ok(());
        }

        if let Some(exe) = doc.mnt_exe {
            self.tot_mnt_exe = self.tot_mnt_exe.add_monto(exe)?;
        }
        if let Some(neto) = doc.mnt_neto {
            self.tot_mnt_neto = self.tot_mnt_neto.add_monto(neto)?;
        }
        if let Some(iva) = doc.mnt_iva {
            self.tot_mnt_iva = self.tot_mnt_iva.add_monto(iva)?;
        }
        for iva in &doc.iva_no_rec {
            let previous = self.iva_no_rec.get(&iva.codigo).copied();
            let total = acumular(previous.unwrap_or((0, Monto::ZERO)), iva.monto)?;
            self.iva_no_rec.insert(iva.codigo, total);
        }
        if let Some(comun) = doc.iva_uso_comun {
            let previous = self.iva_uso_comun.unwrap_or((0, Monto::ZERO));
            self.iva_uso_comun = Some(acumular(previous, comun)?);
        }
        for impuesto in &doc.otros_imp {
            let previous = self.otros_imp.get(&impuesto.codigo).copied();
            let total = previous.unwrap_or(Monto::ZERO).add_monto(impuesto.monto)?;
            self.otros_imp.insert(impuesto.codigo, total);
        }
        let total = doc.mnt_total_efectivo()?;
        self.tot_mnt_total = self.tot_mnt_total.add_monto(total)?;
        Ok(())
    }

    fn into_totales(self, factor: Option<FactorProporcionalidad>) -> Result<TotalesPeriodo, Error> {
        let tot_iva_uso_comun = match (self.iva_uso_comun, factor) {
            (None, _) => None,
            (Some(_), None) => {
                return Err(Error::DteValidation(
                    "shared-use IVA needs the proportionality factor of the period".into(),
                ));
            }
            (Some((operaciones, iva)), Some(factor)) => Some(TotalUsoComun {
                operaciones,
                iva,
                factor,
                credito: factor.aplicar(iva)?,
            }),
        };
        Ok(TotalesPeriodo {
            tpo_doc: self.tipo,
            tot_doc: self.tot_doc,
            tot_anulado: if self.tot_anulado > 0 {
                Some(self.tot_anulado)
            } else {
                None
            },
            tot_mnt_exe: self.tot_mnt_exe,
            tot_mnt_neto: self.tot_mnt_neto,
            tot_mnt_iva: self.tot_mnt_iva,
            tot_iva_no_rec: self
                .iva_no_rec
                .into_iter()
                .map(|(codigo, (operaciones, monto))| TotalIvaNoRec {
                    codigo,
                    operaciones,
                    monto,
                })
                .collect(),
            tot_iva_uso_comun,
            tot_otros_imp: self
                .otros_imp
                .into_iter()
                .map(|(codigo, monto)| TotalOtroImpuesto { codigo, monto })
                .collect(),
            tot_mnt_total: self.tot_mnt_total,
        })
    }
}

/// Electronic Purchase and Sales Ledger (`LibroCompraVenta` in SII IECV schema).
///
/// Wraps an `<EnvioLibro>` containing `<Caratula>`, optional `<ResumenPeriodo>`,
/// `<Detalle>` records, and carries an enveloped `XMLDSig` signature over the
/// `<EnvioLibro ID="...">` element (RF-01, RF-02, `docs/md/dte-spec.md` §8).
///
/// # Example
///
/// ```
/// use sii::libro::{LibroCompraVenta, PeriodoTributario, TipoOperacion};
/// use sii::types::Rut;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let emisor_rut = Rut::new(76_086_428, '5')?;
/// let envia_rut = Rut::new(12_345_678, '5')?;
/// let resol_date = sii::dte::parse_date("2026-01-15")?;
///
/// let libro = LibroCompraVenta::nuevo(
///     emisor_rut,
///     envia_rut,
///     PeriodoTributario::new(2026, 11)?,
///     resol_date,
///     0,
///     TipoOperacion::Venta,
/// );
/// assert_eq!(libro.caratula().rut_emisor_libro, emisor_rut);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct LibroCompraVenta {
    caratula: CaratulaLibro,
    envio_id: String,
    detalles: Vec<DetalleLibro>,
    totales_manuales: Vec<TotalesPeriodo>,
    factor_proporcionalidad: Option<FactorProporcionalidad>,
}

impl LibroCompraVenta {
    /// Creates a new `LibroCompraVenta` builder.
    ///
    /// Automatically generates a default `envio_id` as `Libro_{emisor}_{periodo}`.
    #[must_use]
    pub fn nuevo(
        rut_emisor: Rut,
        rut_envia: Rut,
        periodo: PeriodoTributario,
        fch_resol: time::Date,
        nro_resol: u32,
        tipo_operacion: TipoOperacion,
    ) -> Self {
        let default_id = format!("Libro_{}_{}", rut_emisor.body(), periodo.to_compact_str());
        Self {
            caratula: CaratulaLibro::new(
                rut_emisor,
                rut_envia,
                periodo,
                fch_resol,
                nro_resol,
                tipo_operacion,
            ),
            envio_id: default_id,
            detalles: Vec::new(),
            totales_manuales: Vec::new(),
            factor_proporcionalidad: None,
        }
    }

    /// Sets the share of the shared-use IVA that gives credit in the period. Required when a purchase has
    /// [`DetalleLibro::iva_uso_comun`].
    #[must_use]
    pub fn factor_proporcionalidad(mut self, factor: FactorProporcionalidad) -> Self {
        self.factor_proporcionalidad = Some(factor);
        self
    }

    /// Sets the ledger kind ([`TipoLibro::Mensual`], [`TipoLibro::Especial`], [`TipoLibro::Rectifica`]).
    #[must_use]
    pub fn tipo_libro(mut self, tipo: TipoLibro) -> Self {
        self.caratula.tipo_libro = tipo;
        self
    }

    /// Sets the submission kind ([`TipoEnvio::Total`], [`TipoEnvio::Parcial`], etc.).
    #[must_use]
    pub fn tipo_envio(mut self, tipo: TipoEnvio) -> Self {
        self.caratula.tipo_envio = tipo;
        self
    }

    /// Sets the notification folio. The SII requires it in an [`TipoLibro::Especial`] ledger.
    #[must_use]
    pub fn folio_notificacion(mut self, folio: u64) -> Self {
        self.caratula.folio_notificacion = Some(folio);
        self
    }

    /// Sets a custom XML ID for the `<EnvioLibro ID="...">` element.
    #[must_use]
    pub fn envio_id(mut self, id: impl Into<String>) -> Self {
        self.envio_id = id.into();
        self
    }

    /// Returns a reference to the ledger's cover metadata.
    #[must_use]
    pub const fn caratula(&self) -> &CaratulaLibro {
        &self.caratula
    }

    /// Returns the ID attribute value used on the `<EnvioLibro>` element.
    #[must_use]
    pub fn envio_id_str(&self) -> &str {
        &self.envio_id
    }

    /// Adds a single document record to the ledger.
    pub fn agregar_detalle(&mut self, detalle: DetalleLibro) -> &mut Self {
        self.detalles.push(detalle);
        self
    }

    /// Converts and adds an existing [`Dte`] to the ledger according to the ledger's operation kind.
    pub fn agregar_dte(&mut self, dte: &Dte) -> &mut Self {
        let detalle = DetalleLibro::from_dte(dte, self.caratula.tipo_operacion);
        self.agregar_detalle(detalle)
    }

    /// Converts and adds an existing stamped [`DteTimbrado`] to the ledger.
    pub fn agregar_dte_timbrado(&mut self, dte: &DteTimbrado) -> &mut Self {
        self.agregar_dte(dte.dte())
    }

    /// Adds manual summary totals for a document type.
    ///
    /// When manual totals are supplied, auto-aggregation from detail rows is skipped.
    pub fn agregar_totales(&mut self, totales: TotalesPeriodo) -> &mut Self {
        self.totales_manuales.push(totales);
        self
    }

    /// Returns a slice of all document details currently held in the ledger.
    #[must_use]
    pub fn detalles(&self) -> &[DetalleLibro] {
        &self.detalles
    }

    /// Returns the number of document detail lines in the ledger.
    #[must_use]
    pub fn len(&self) -> usize {
        self.detalles.len()
    }

    /// Returns `true` if the ledger contains no document detail lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.detalles.is_empty()
    }

    /// Calculates or returns the summary totals for the tax period.
    ///
    /// If manual totals were added with [`Self::agregar_totales`], those are returned.
    /// Otherwise, totals are dynamically computed from [`Self::detalles`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidMonto`] or [`Error::DteValidation`] if summation overflows, or if there is
    /// shared-use IVA and no [`Self::factor_proporcionalidad`].
    pub fn calcular_totales(&self) -> Result<Vec<TotalesPeriodo>, Error> {
        if !self.totales_manuales.is_empty() {
            return Ok(self.totales_manuales.clone());
        }

        let mut groups: BTreeMap<u16, TotalesAccumulator> = BTreeMap::new();
        for doc in &self.detalles {
            let entry = groups
                .entry(doc.tipo_doc.code())
                .or_insert_with(|| TotalesAccumulator::new(doc.tipo_doc));
            entry.add_document(doc)?;
        }

        groups
            .into_values()
            .map(|group| group.into_totales(self.factor_proporcionalidad))
            .collect()
    }

    /// Serializes the unsigned ledger XML, timestamping `TmstFirma` from `clock`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if serialization fails, calculations overflow, a document breaks a limit of the
    /// format, or an [`TipoLibro::Especial`] ledger has no notification folio.
    pub fn to_xml(&self, clock: &dyn Clock) -> Result<Vec<u8>, Error> {
        if self.caratula.tipo_libro == TipoLibro::Especial
            && self.caratula.folio_notificacion.is_none()
        {
            return Err(Error::DteValidation(
                "an ESPECIAL ledger needs FolioNotificacion".into(),
            ));
        }
        let mut out = String::new();
        let _ = write!(
            out,
            "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><LibroCompraVenta xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://www.sii.cl/SiiDte LibroCV_v10.xsd\" version=\"1.0\"><EnvioLibro ID=\"{}\">",
            self.envio_id
        );
        write_caratula(&mut out, &self.caratula);
        let totales = self.calcular_totales()?;
        write_resumen_periodo(&mut out, &totales);
        for d in &self.detalles {
            write_detalle(&mut out, d)?;
        }
        let tmst = format_timestamp(&clock.now());
        let _ = write!(
            out,
            "<TmstFirma>{tmst}</TmstFirma></EnvioLibro></LibroCompraVenta>"
        );
        Ok(out.into_bytes())
    }

    /// Builds and digitally signs the ledger document.
    ///
    /// Signs the `<EnvioLibro ID="...">` element with an enveloped `XMLDSig` signature
    /// inserted right before the closing `</LibroCompraVenta>` tag (RF-02, SIG-01).
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if serialization or signing fails.
    pub fn firmar(
        &self,
        clock: &dyn Clock,
        signer: &dyn Signer,
        cert: &dyn Certificate,
        options: SignatureOptions,
    ) -> Result<Vec<u8>, Error> {
        let xml = self.to_xml(clock)?;
        sign_targeting_before(
            &xml,
            &self.envio_id,
            "</LibroCompraVenta>",
            signer,
            cert,
            options,
        )
    }
}

fn write_caratula(out: &mut String, c: &CaratulaLibro) {
    let _ = write!(
        out,
        "<Caratula><RutEmisorLibro>{emisor}</RutEmisorLibro><RutEnvia>{envia}</RutEnvia><PeriodoTributario>{periodo}</PeriodoTributario><FchResol>{resol}</FchResol><NroResol>{nro}</NroResol><TipoOperacion>{operacion}</TipoOperacion><TipoLibro>{libro}</TipoLibro><TipoEnvio>{envio}</TipoEnvio>",
        emisor = c.rut_emisor_libro,
        envia = c.rut_envia,
        periodo = c.periodo_tributario,
        resol = format_date(&c.fch_resol),
        nro = c.nro_resol,
        operacion = c.tipo_operacion.as_str(),
        libro = c.tipo_libro.as_str(),
        envio = c.tipo_envio.as_str(),
    );
    if let Some(folio) = c.folio_notificacion {
        let _ = write!(out, "<FolioNotificacion>{folio}</FolioNotificacion>");
    }
    out.push_str("</Caratula>");
}

fn write_resumen_periodo(out: &mut String, totales: &[TotalesPeriodo]) {
    if totales.is_empty() {
        return;
    }
    out.push_str("<ResumenPeriodo>");
    for t in totales {
        let _ = write!(
            out,
            "<TotalesPeriodo><TpoDoc>{tpo}</TpoDoc><TotDoc>{tot_doc}</TotDoc>",
            tpo = t.tpo_doc.code(),
            tot_doc = t.tot_doc,
        );
        if let Some(anulado) = t.tot_anulado {
            if anulado > 0 {
                let _ = write!(out, "<TotAnulado>{anulado}</TotAnulado>");
            }
        }
        let _ = write!(
            out,
            "<TotMntExe>{exe}</TotMntExe><TotMntNeto>{neto}</TotMntNeto><TotMntIVA>{iva}</TotMntIVA>",
            exe = t.tot_mnt_exe.as_pesos(),
            neto = t.tot_mnt_neto.as_pesos(),
            iva = t.tot_mnt_iva.as_pesos(),
        );
        for iva in &t.tot_iva_no_rec {
            let _ = write!(
                out,
                "<TotIVANoRec><CodIVANoRec>{codigo}</CodIVANoRec><TotOpIVANoRec>{operaciones}</TotOpIVANoRec><TotMntIVANoRec>{monto}</TotMntIVANoRec></TotIVANoRec>",
                codigo = iva.codigo.code(),
                operaciones = iva.operaciones,
                monto = iva.monto.as_pesos(),
            );
        }
        if let Some(comun) = t.tot_iva_uso_comun {
            let _ = write!(
                out,
                "<TotOpIVAUsoComun>{operaciones}</TotOpIVAUsoComun><TotIVAUsoComun>{iva}</TotIVAUsoComun><FctProp>{factor}</FctProp><TotCredIVAUsoComun>{credito}</TotCredIVAUsoComun>",
                operaciones = comun.operaciones,
                iva = comun.iva.as_pesos(),
                factor = comun.factor,
                credito = comun.credito.as_pesos(),
            );
        }
        for impuesto in &t.tot_otros_imp {
            let _ = write!(
                out,
                "<TotOtrosImp><CodImp>{codigo}</CodImp><TotMntImp>{monto}</TotMntImp></TotOtrosImp>",
                codigo = impuesto.codigo,
                monto = impuesto.monto.as_pesos(),
            );
        }
        let _ = write!(
            out,
            "<TotMntTotal>{total}</TotMntTotal></TotalesPeriodo>",
            total = t.tot_mnt_total.as_pesos(),
        );
    }
    out.push_str("</ResumenPeriodo>");
}

fn write_detalle(out: &mut String, d: &DetalleLibro) -> Result<(), Error> {
    d.validar()?;
    let _ = write!(
        out,
        "<Detalle><TpoDoc>{tpo}</TpoDoc><NroDoc>{nro}</NroDoc>",
        tpo = d.tipo_doc.code(),
        nro = d.nro_doc,
    );
    if d.anulado {
        out.push_str("<Anulado>A</Anulado>");
    }
    if let Some(tasa) = d.tasa_imp {
        let _ = write!(out, "<TasaImp>{tasa}</TasaImp>");
    }
    if let Some(fch) = d.fch_doc {
        let _ = write!(out, "<FchDoc>{}</FchDoc>", format_date(&fch));
    }
    if let Some(ref rut) = d.rut_doc {
        let _ = write!(out, "<RUTDoc>{rut}</RUTDoc>");
    }
    if let Some(ref rzn) = d.rzn_soc {
        let escaped = quick_xml::escape::escape(rzn);
        let _ = write!(out, "<RznSoc>{escaped}</RznSoc>");
    }
    if let Some(exe) = d.mnt_exe {
        let _ = write!(out, "<MntExe>{}</MntExe>", exe.as_pesos());
    }
    if let Some(neto) = d.mnt_neto {
        let _ = write!(out, "<MntNeto>{}</MntNeto>", neto.as_pesos());
    }
    if let Some(iva) = d.mnt_iva {
        let _ = write!(out, "<MntIVA>{}</MntIVA>", iva.as_pesos());
    }
    for iva in &d.iva_no_rec {
        let _ = write!(
            out,
            "<IVANoRec><CodIVANoRec>{}</CodIVANoRec><MntIVANoRec>{}</MntIVANoRec></IVANoRec>",
            iva.codigo.code(),
            iva.monto.as_pesos(),
        );
    }
    if let Some(comun) = d.iva_uso_comun {
        let _ = write!(out, "<IVAUsoComun>{}</IVAUsoComun>", comun.as_pesos());
    }
    for impuesto in &d.otros_imp {
        let _ = write!(out, "<OtrosImp><CodImp>{}</CodImp>", impuesto.codigo);
        if let Some(tasa) = impuesto.tasa {
            let _ = write!(out, "<TasaImp>{tasa}</TasaImp>");
        }
        let _ = write!(
            out,
            "<MntImp>{}</MntImp></OtrosImp>",
            impuesto.monto.as_pesos()
        );
    }
    if let Some(total) = d.mnt_total {
        let _ = write!(out, "<MntTotal>{}</MntTotal>", total.as_pesos());
    } else if d.mnt_neto.is_some() || d.mnt_exe.is_some() || d.mnt_iva.is_some() {
        let total = d.mnt_total_efectivo()?;
        let _ = write!(out, "<MntTotal>{}</MntTotal>", total.as_pesos());
    }
    out.push_str("</Detalle>");
    Ok(())
}
