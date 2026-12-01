#!/usr/bin/env bash
# Obsoleto: la UI ya no usa SVG sueltos en assets/icons/*.svg.
#
# Los iconos de la interfaz se generan desde los maestros de
# assets/icons/src/{24,16}/ hacia assets/icons/png/{16,20,24,32}/. Este script
# redirige al generador actual para no volver a crear PNG planos en
# assets/icons/png/ que no coinciden con las rutas que embebe icons.rs:
#
#   ./packaging/generate-ui-icons.sh
#
# El logo de marca (assets/icons/png/logo.png) es intocable y no se regenera aquí.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
echo "scripts/build-icons.sh está obsoleto; usando packaging/generate-ui-icons.sh" >&2
exec "$root/packaging/generate-ui-icons.sh" "$@"
