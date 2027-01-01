# TASK-FIX-14: Un envío a medio revisar no está aceptado

| Atributo | Detalle |
|:--|:--|
| **ID** | `FIX-14` |
| **Estado** | ✅ integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`) |
| **Depende de** | TRANSPORT-01 |
| **Rama** | `dev/nube-1230-sin-probar` |
| **Prioridad** | P0 (bloquea CERT-99) |

## 1. Contexto

`client::classify_estado` se comparó con la guía del SII para consultar un envío (`estado_envio.pdf`, §3.3 y §3.5). Tres lecturas no
calzaban, y la clasificación decide si un documento se muestra como válido:

1. `SOK` (esquema validado), `CRT` (carátula OK) y `FOK` (firma validada) se daban por **aceptados**. Son pasos previos a revisar los
   documentos: uno rechazado después quedaba como aceptado, porque el host deja de consultar.
2. Los códigos negativos (-1 a -14) se daban por **rechazos**. Son errores de la consulta, como "RUT usuario no existe".
3. `EPR` con todos los documentos con reparos (aceptados 0, reparos 1) quedaba **en proceso** para siempre.

## 2. Requerimientos

- **RF-01** Solo `EPR` con documentos válidos, o un texto que diga aceptado, es `Aceptado`.
- **RF-02** Un código negativo deja el estado como estaba: `EnProceso`, con el código y la glosa.
- **RF-03** Un documento con reparos cuenta como válido.

## Reporte

**2026-12-30. Programada en la nube: no se compiló ni se corrió ningún test.** Cambian tres tests que fijaban la lectura anterior y se
agrega uno para `EPR` con reparos.

- **Inferido, no escrito por el SII:** su guía no dice si `ACEPTADOS` incluye los documentos con reparos. Se acepta con cualquiera de
  los dos contadores, así que vale en ambos casos.
- **Quien use el SDK:** un envío que antes se aceptaba en `SOK` ahora sigue en proceso hasta `EPR`. Hay que seguir consultando.
- **Por correr:** los comandos de AGENTS.md §8.

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
