#!/usr/bin/env python3
"""Regenera solo el wordmark (assets/icons/logo.svg) vía el servidor MCP de Inkscape.

Los iconos de la UI ya no se exportan desde assets/icons/*.svg: viven como
maestros en assets/icons/src/{24,16}/ y se generan con
`packaging/generate-ui-icons.sh`. Este script queda únicamente para el logo de
marca, que es intocable desde generate-ui-icons.sh.

Run with:
    uv run --with inkscape-mcp --with mcp python scripts/export_icons_mcp.py

El wordmark exporta a su tamaño intrínseco 422x57.
"""
import asyncio
import sys
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def main() -> None:
    root = Path(__file__).resolve().parent.parent
    icons = [root / "assets" / "icons" / "logo.svg"]
    out = root / "assets" / "icons" / "png"
    out.mkdir(parents=True, exist_ok=True)
    params = StdioServerParameters(command="uvx", args=["inkscape-mcp"])
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as session:
            await session.initialize()
            result = await session.call_tool(
                "inkscape_file",
                {
                    "operation": "batch_convert",
                    "input_paths": [str(path) for path in icons],
                    "output_dir": str(out),
                    "format": "png",
                },
            )
            for content in result.content:
                text = getattr(content, "text", None)
                if text:
                    print(text)
            if result.is_error:
                sys.exit(1)


if __name__ == "__main__":
    asyncio.run(main())
