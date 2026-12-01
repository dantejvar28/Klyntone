# Iconos de Klyntone

El original vive en [`assets/branding/klyntone-icon.svg`](../../assets/branding/klyntone-icon.svg)
y en [`packaging/klyntone.svg`](../klyntone.svg). Las letras están convertidas a
trazos para que el icono no dependa de ninguna fuente instalada.

## Tamaños incluidos

| Destino | Archivos |
| --- | --- |
| Linux (hicolor) | `hicolor/{16,22,24,32,48,64,96,128,256,512}/apps/klyntone.png` + `../klyntone.svg` |
| Windows | `klyntone.ico` (16, 24, 32, 48, 64, 128 y 256 px) |
| macOS | `klyntone.icns` (16 a 1024 px) y `macos/icon_*.png` |
| Web / favicon | `web/favicon.ico` (16, 32 y 48 px), `web/favicon-*.png`, `web/apple-touch-icon.png` (180 px) y `web/site.webmanifest` |
| Tiendas / documentación | `klyntone-1024.png` |

## Regenerar

Con Inkscape instalado:

```sh
./packaging/generate-icons.sh
```

El script exporta cada tamaño con la CLI de Inkscape y arma los contenedores
`.ico` y `.icns` sin dependencias extra.
