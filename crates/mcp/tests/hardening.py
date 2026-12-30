#!/usr/bin/env python3
"""Actual broker + isolated native worker: a source broken after import must never publish."""
import json,pathlib,sys,tempfile,time,wave
from stdio_smoke import Client,make_wav,idle_measure

def poll_error(client):
    deadline=time.monotonic()+60
    while time.monotonic()<deadline:
        r=client.request("tools/call",{"name":"render_status","arguments":{}})["result"]
        body=json.loads(r["content"][0]["text"])
        if r.get("isError"):
            assert "decode" in body["error"].lower() or "render" in body["error"].lower(),body
            return
        assert body["state"]=="running",body
        time.sleep(.05)
    raise TimeoutError("worker did not report the decode error")

def main():
    exe=pathlib.Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="outtake-hardening-") as td:
        root=pathlib.Path(td);c=Client(exe,root)
        try:
            path=root/"tone.wav";make_wav(path)
            p=c.call("project_create",{"name":"Strict decoder","width":640,"height":360,"fps":{"n":30,"d":1}})
            m=c.call("asset_import",{"path":"tone.wav","expected_revision":p["revision"]})
            rev=c.call("edit_batch",{"expected_revision":m["revision"],"operations":[{"op":"place_media","media_id":m["media_id"],"at":0,"track_id":3}]})["revision"]
            path.write_bytes(b"damaged source")
            c.call("render_start",{"kind":"Sound","path":"must-not-exist.wav","expected_revision":rev,"start":0,"end":1})
            poll_error(c)
            assert not (root/"must-not-exist.wav").exists()
            assert not list(root.glob(".outtake-mcp-*")),list(root.iterdir())
            existing=root/"existing.wav";existing.write_bytes(b"unchanged")
            c.call("render_start",{"kind":"Sound","path":existing.name,"expected_revision":rev,"start":0,"end":1},err=True)
            assert existing.read_bytes()==b"unchanged"
            # Audio analysis must report silence as no beat instead of 0 BPM.
            silent=root/"silent.wav"
            with wave.open(str(silent),"wb") as f: f.setparams((1,2,48000,0,"NONE","not compressed"));f.writeframes(b"\0\0"*48000*4)
            c.call("media_analysis_start",{"path":"silent.wav","kind":"beats","stream":0})
            deadline=time.monotonic()+30
            while time.monotonic()<deadline:
                r=c.request("tools/call",{"name":"render_status","arguments":{}})["result"]
                body=json.loads(r["content"][0]["text"])
                if r.get("isError"):
                    assert "Insufficient audio" in body["error"],body
                    break
                assert body["state"]=="running",body
                time.sleep(.05)
            else: raise TimeoutError("silent beat analysis did not finish")
            idle=idle_measure(c);print("Strict decode, no-overwrite, silent beat and idle gates passed",idle,flush=True)
            c.finish()
        finally:c.close()
if __name__=="__main__":main()
