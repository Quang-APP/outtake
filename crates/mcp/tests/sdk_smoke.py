#!/usr/bin/env python3
"""Integration with the official MCP Python SDK (pip install mcp==1.29.0)."""
import argparse, asyncio, importlib.metadata, pathlib, tempfile
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def run(exe):
    with tempfile.TemporaryDirectory(prefix="outtake-sdk-") as root:
        params=StdioServerParameters(command=str(exe.resolve()),args=["--root",root])
        async with stdio_client(params) as (reader,writer):
            async with ClientSession(reader,writer) as client:
                negotiated=await client.initialize()
                assert negotiated.protocolVersion in {"2025-11-25","2025-06-18","2025-03-26","2024-11-05"}
                tools=await client.list_tools()
                assert len(tools.tools)>=24
                result=await client.call_tool("project_create",{"name":"Official SDK test","width":640,"height":360,"fps":{"n":30,"d":1}})
                assert not result.isError
                result=await client.call_tool("project_summary",{})
                assert not result.isError and "Official SDK test" in result.content[0].text
                print("Official MCP SDK",importlib.metadata.version("mcp"),"protocol",negotiated.protocolVersion,"tools",len(tools.tools),"PASS")

if __name__=="__main__":
    parser=argparse.ArgumentParser();parser.add_argument("exe",type=pathlib.Path)
    asyncio.run(run(parser.parse_args().exe))
