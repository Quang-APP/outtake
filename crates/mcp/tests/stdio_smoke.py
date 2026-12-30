#!/usr/bin/env python3
"""Real stdio MCP integration test and on-demand worker/preview demo. Synthetic assets only."""
import argparse, json, os, pathlib, subprocess, sys, tempfile, time, wave, struct, math, statistics

class Client:
    def __init__(self, executable, root, version="2025-11-25"):
        self.n=0
        start=time.perf_counter()
        # MCP stdio uses UTF-8 JSON, not the host's locale (Windows ANSI code page).
        self.p=subprocess.Popen([str(executable),"--root",str(root)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding="utf-8",errors="strict",bufsize=1)
        # Modern client discovery probe legitimately falls back; no falsely advertised 2026 protocol.
        assert self.request("server/discover",{}).get("error",{}).get("code")==-32601
        r=self.request("initialize",{"protocolVersion":version,"capabilities":{},"clientInfo":{"name":"outtake-smoke","version":"1"}})
        assert r["result"]["protocolVersion"]==version,r
        self.latency=(time.perf_counter()-start)*1000
        self.notify("notifications/initialized",{})
    def request(self,method,params):
        self.n+=1
        self.p.stdin.write(json.dumps({"jsonrpc":"2.0","id":self.n,"method":method,"params":params},ensure_ascii=False)+"\n");self.p.stdin.flush()
        line=self.p.stdout.readline()
        assert line, f"Unexpected EOF: {self.p.stderr.read()}"
        r=json.loads(line);assert r["id"]==self.n,r
        return r
    def notify(self,method,params):
        self.p.stdin.write(json.dumps({"jsonrpc":"2.0","method":method,"params":params},ensure_ascii=False)+"\n");self.p.stdin.flush()
    def call(self,name,args={},err=False,raw=False):
        res=self.request("tools/call",{"name":name,"arguments":args})["result"]
        assert res.get("isError",False)==err,(name,res)
        body=json.loads(res["content"][0]["text"])
        if "structuredContent" in res: assert body==res["structuredContent"]
        return (body,res) if raw else body
    def finish(self):
        self.p.stdin.close()
        assert self.p.wait(timeout=5)==0,self.p.stderr.read()
        assert not self.p.stdout.read(),"Notification emitted a response"
        self.p.stdout.close();self.p.stderr.close()
    def close(self):
        if self.p.poll() is None:
            self.p.kill();self.p.wait()

def ticks(pid):
    s=pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")",1)[1].split()
    return int(s[11])+int(s[12])
def idle_measure(c):
    if not pathlib.Path("/proc",str(c.p.pid)).exists():return {}
    pid=c.p.pid
    before=ticks(pid)
    status=pathlib.Path(f"/proc/{pid}/status").read_text()
    rss=int(next(l.split()[1] for l in status.splitlines() if l.startswith("VmRSS:")))
    child_file=pathlib.Path(f"/proc/{pid}/task/{pid}/children")
    children=child_file.read_text().strip() if child_file.exists() else None
    assert not children,children
    maps=pathlib.Path(f"/proc/{pid}/maps").read_text()
    assert not any(lib in maps.lower() for lib in ["libavcodec","libavformat","libvulkan","whisper"])
    for fd in pathlib.Path(f"/proc/{pid}/fd").iterdir():
        assert not os.readlink(fd).startswith("socket:"),f"Unexpected socket: {fd}"
    time.sleep(2)
    after=ticks(pid)
    assert after==before,(before,after)
    return {"idle_seconds":2,"cpu_ticks":after-before,"rss_kib":rss,"children":children,"native_media_libraries_loaded":False,"socket_count":0}

def make_wav(path):
    # A short original test tone; no copyrighted music or recorded voice.
    with wave.open(str(path),"wb") as f:
        f.setparams((1,2,48000,0,"NONE","not compressed"))
        f.writeframes(b"".join(struct.pack("<h",int(10000*math.sin(i*2*math.pi*440/48000))) for i in range(48000*2)))

def scenario(exe,root,media,film=False):
    c=Client(exe,root)
    try:
        tools=c.request("tools/list",{})["result"]["tools"];names={t["name"] for t in tools}
        assert len(names)==len(tools) and len(names)>=20
        assert all(t["inputSchema"]["type"]=="object" for t in tools)
        print(f"Negotiated MCP; {len(names)} tools, startup {c.latency:.3f} ms",flush=True)
        metrics=idle_measure(c); print("Idle:",json.dumps(metrics),flush=True)
        info=c.call("app_info");assert info["native_media_worker_installed"]==media,info
        cat=c.call("effect_catalog");assert len(cat["visual_effects"])>30
        # Exercise real UTF-8 in both transport directions, including non-BMP text.
        title="MCP • Motion study — Chuyển động / 動画 / 🎬"
        p=c.call("project_create",{"name":title,"width":640,"height":360,"fps":{"n":30,"d":1}})
        assert p["name"]==title,ascii(p["name"])
        rev=p["revision"]
        ops=[
            {"op":"project_settings","background":[0.03,0.06,0.12]},
            {"op":"add_shape","at":0,"duration":3,"track_id":1,"figure":"Box","fill":[0.06,0.18,0.28,1],"width":1.6,"height":0.8},
            {"op":"add_shape","at":0,"duration":3,"track_id":2,"figure":"Oval","fill":[0.09,0.85,0.68,1],"width":0.44,"height":0.44,"x":-0.48},
            {"op":"add_text","at":0,"duration":3,"track_id":2,"text":"OUTTAKE • MCP","size":0.095,"y":-0.34,"color":[1,1,1,1]},
            {"op":"add_text","at":0,"duration":3,"track_id":2,"text":"Native timeline  •  On-demand worker","size":0.045,"y":0.35,"color":[0.8,0.9,0.96,1]},
            {"op":"add_marker","at":1.5,"name":"Review frame"}
        ]
        dry=c.call("edit_batch",{"expected_revision":rev,"dry_run":True,"operations":ops})
        assert dry["revision"]==rev and c.call("project_summary")["clip_count"]==0
        committed=c.call("edit_batch",{"expected_revision":rev,"operations":ops})
        assert dry["results"]==committed["results"]
        rev=committed["revision"];oval=committed["results"][2]["clip_id"]
        p=c.call("edit_batch",{"expected_revision":rev,"operations":[{"op":"set_animation","id":oval,"property":"x","animation":[{"t":0,"v":-0.48,"ease":"Soft"},{"t":720000,"v":0.48}]},{"op":"add_effect","id":oval,"kind":"blur","parameters":[0.08]}]})
        rev=p["revision"]
        before=c.call("project_summary")
        c.call("edit_batch",{"expected_revision":rev,"operations":[{"op":"add_marker","at":2,"name":"Rollback"},{"op":"set_clip","id":999999,"name":"Invalid"}]},err=True)
        assert c.call("project_summary")==before
        c.call("edit_batch",{"expected_revision":rev-1,"operations":[{"op":"add_marker","at":2,"name":"Stale"}]},err=True)
        u=c.call("undo",{"expected_revision":rev});assert u["revision"]>rev
        rev=c.call("redo",{"expected_revision":u["revision"]})["revision"]
        detail=c.call("project_inspect",{"kind":"clip","id":oval});assert detail["object"]["place"]["x"][1]["v"]>0
        page=c.call("project_inspect",{"kind":"clips","limit":2});assert page["total"]==4 and page["next_offset"]==2
        assert c.call("project_validate")["structurally_valid"]
        c.call("project_save",{"path":"../outside.outtake","expected_revision":rev},err=True)
        if os.name=="posix":
            (root/"escape").symlink_to(root.parent)
            c.call("project_save",{"path":"escape/blocked.outtake","expected_revision":rev},err=True)
        if media:
            # Native analyzer and helper operations, including dry-run rollback.
            before=c.call("project_summary")
            for helper in [
                {"kind":"punch","clip_id":oval,"at":0.6},
                {"kind":"reshape","width":360,"height":640},
                {"kind":"zoom_to","clip_id":oval,"clicks":[[1.2,0.6,0.55]],"strength":0.4},
            ]:
                result=c.call("timeline_helper",{"expected_revision":rev,"dry_run":True,**helper})
                assert result["revision"]==rev
                assert c.call("project_summary")==before
            wav=root/"tone.wav";make_wav(wav)
            probe=c.call("asset_probe",{"path":str(wav)});assert probe["media"]["kind"]=="Sound"
            analysis=c.call("audio_analyze",{"path":"tone.wav","stream":0,"start":0,"end":1})
            assert 0.28<analysis["peak"]<0.32 and analysis["near_full_scale_samples"]==0,analysis
            c.call("media_analysis_start",{"path":"tone.wav","kind":"silence","stream":0})
            deadline=time.monotonic()+30
            while True:
                status=c.call("render_status")
                if status["state"]=="completed":break
                assert time.monotonic()<deadline
                time.sleep(.1)
            assert status["result"]["quiet_ranges_seconds"]==[],status
            # Malicious-looking playlist disguised as a normal media filename must not be decoded.
            (root/"disguised.mp4").write_text("#EXTM3U\n#EXTINF:1,\nhttps://example.invalid/blocked.wav\n")
            c.call("asset_probe",{"path":"disguised.mp4"},err=True)
            m=c.call("asset_import",{"path":"tone.wav","expected_revision":rev})
            rev=m["revision"]
            rev=c.call("edit_batch",{"expected_revision":rev,"operations":[{"op":"place_media","media_id":m["media_id"],"at":0,"track_id":3}]})["revision"]
            (root/"caption.srt").write_text("1\n00:00:01,000 --> 00:00:02,000\nNative rendering\n\n")
            captions=c.call("caption_import",{"path":"caption.srt","expected_revision":rev,"size":0.045,"y":0.25})
            rev=captions["revision"]
            c.call("caption_export",{"path":"caption-export.srt","track_id":captions["track_id"],"expected_revision":rev})
            assert "Native rendering" in (root/"caption-export.srt").read_text()
            for kind,path in [("Picture","preview.png"),("Sound","mix.wav"),("Gif","motion.gif")]+([("Film","motion.mp4")] if film else []):
                c.call("render_start",{"path":path,"kind":kind,"expected_revision":rev,"start":1.5 if kind=="Picture" else 0,"end":2 if kind!="Picture" else 3,"width":640 if kind=="Picture" else 320,"height":360 if kind=="Picture" else 180,"fps":{"n":12,"d":1}})
                deadline=time.monotonic()+120
                while True:
                    status=c.call("render_status")
                    if status["state"]=="completed":break
                    assert time.monotonic()<deadline,"Render timeout"
                    time.sleep(.2)
                assert (root/path).stat().st_size>10,status
                print(kind,status,flush=True)
            preview,raw=c.call("read_preview",{"path":"preview.png"},raw=True)
            assert raw["content"][1]["type"]=="image" and raw["content"][1]["mimeType"]=="image/png"
            import base64
            assert base64.b64decode(raw["content"][1]["data"])==(root/"preview.png").read_bytes()
            assert "data" not in preview
            c.call("render_start",{"path":"cancel.gif","kind":"Gif","expected_revision":rev,"start":0,"end":3,"width":640,"height":360})
            assert c.call("render_cancel")["state"]=="cancelled"
            assert not (root/"cancel.gif").exists()
        else:
            c.call("asset_probe",{"path":"missing.wav"},err=True)
        c.call("project_save",{"path":"motion.outtake","expected_revision":rev})
        original=(root/"motion.outtake").read_bytes()
        assert json.loads(original.decode("utf-8"))["name"]==title
        c.call("project_save",{"path":"motion.outtake","expected_revision":rev},err=True)
        assert (root/"motion.outtake").read_bytes()==original
        c.call("project_close",{})
        reopened=c.call("project_open",{"path":"motion.outtake"})["name"]
        assert reopened==title,ascii(reopened)
        # Start a worker and close the transport; no output should publish or child remain.
        if media:
            rev=c.call("project_summary")["revision"]
            c.call("render_start",{"path":"eof.gif","kind":"Gif","expected_revision":rev,"start":0,"end":3,"width":640,"height":360})
        c.finish()
        if media: assert not (root/"eof.gif").exists()
        print("PASS: native project, transaction/rollback/revision, inspection, path confinement, save-as, undo/redo, EOF"+(", media decode/audio/PNG/GIF/SRT" if media else ""),flush=True)
    finally:c.close()
    return metrics

if __name__=="__main__":
    args=argparse.ArgumentParser()
    args.add_argument("exe",type=pathlib.Path);args.add_argument("--media",action="store_true");args.add_argument("--film",action="store_true");args.add_argument("--keep",type=pathlib.Path)
    a=args.parse_args();exe=a.exe.resolve()
    if a.keep:
        root=a.keep.resolve();root.mkdir(parents=True,exist_ok=True);scenario(exe,root,a.media,a.film)
    else:
        with tempfile.TemporaryDirectory(prefix="outtake-smoke-") as d:scenario(exe,pathlib.Path(d),a.media,a.film)
