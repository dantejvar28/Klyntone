# Fuentes de iconos de la UI

Maestros SVG de los iconos de la interfaz (ver
[`docs/ui-redesign-plan.md`](../../../docs/ui-redesign-plan.md) §11).

## Estructura

```
src/
  24/<nombre>.svg   trazo 1.5 px, lienzo y área útil 20x20 (margen 2)
  16/<nombre>.svg   trazo 1.25 px, área útil 14x14, redibujado (no escalado)
```

Los PNG se generan con `packaging/generate-ui-icons.sh` en
`assets/icons/png/{16,20,24,32}/`:

| Destino | Fuente | Uso |
| --- | --- | --- |
| `png/16` | maestro 16 | menús, listas y filas de pista |
| `png/20` | maestro 24 | barra de comandos y toolbars |
| `png/24` | maestro 24 | diálogos, tarjetas y estados vacíos |
| `png/32` | maestro 16 a 2× | HiDPI de 16 (uso embebido actual) |

## Reglas

- Un solo estilo: trazo sin relleno, extremos y uniones redondeados, sin
  degradados. Única excepción: el punto de `record` es un círculo relleno.
- El color del maestro es blanco; el tintado lo aplica la app.
- Los maestros deben quedar dentro del área útil con el trazo incluido
  (`2..22` en 24 px, `1..15` en 16 px). El script de generación lo verifica.
- `logo.png` no se genera aquí: es el logo de marca y se mantiene intacto.

## Regenerar

```sh
./packaging/generate-ui-icons.sh
```
