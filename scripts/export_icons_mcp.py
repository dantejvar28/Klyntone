#!/usr/bin/env python3
"""Exports assets/icons/*.svg to 96x96 PNGs through the Inkscape MCP server.

Run with:
    uv run --with inkscape-mcp --with mcp python scripts/export_icons_mcp.py

Most SVGs use width/height 96 with a 24-unit viewBox, so the MCP's default
Inkscape export produces 96x96 pixels. The wordmark exports at its intrinsic
422x57 size.
"""
import asyncio
import sys
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def main() -> None:
    root = Path(__file__).resolve().parent.parent
    icons = sorted((root / "assets" / "icons").glob("*.svg"))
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
