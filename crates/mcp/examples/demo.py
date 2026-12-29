#!/usr/bin/env python3
"""Generate the demonstration as a real native Outtake project, via stdio MCP."""
import argparse, pathlib, sys, time
sys.path.insert(0,str(pathlib.Path(__file__).parent.parent/"tests"))
from stdio_smoke import Client

def main():
    ap=argparse.ArgumentParser();ap.add_argument("exe",type=pathlib.Path);ap.add_argument("directory",type=pathlib.Path);ap.add_argument("--film",action="store_true");args=ap.parse_args()
    root=args.directory.resolve();root.mkdir(parents=True,exist_ok=True)
    c=Client(args.exe.resolve(),root)
    try:
        p=c.call("project_create",{"name":"Outtake • Studio motion / MCP","width":960,"height":540,"fps":{"n":24,"d":1}})
        rev=p["revision"];D=4.0
        ops=[{"op":"project_settings","background":[0.024,0.035,0.065]}]
        def shape(figure,x,y,w,h,rgba):
            ops.append({"op":"add_shape","at":0,"duration":D,"figure":figure,"x":x,"y":y,"width":w,"height":h,"fill":rgba})
        def text(s,x,y,size,col,font="Montserrat"):
            ops.append({"op":"add_text","at":0,"duration":D,"text":s,"font":font,"x":x,"y":y,"size":size,"color":col})
        shape("Box",0,0,1.67,.88,[.043,.083,.144,1])
        shape("Box",-.79,0,.012,.86,[.1,.9,.7,1])
        shape("Box",0,.345,1.50,.003,[.20,.30,.39,1])
        shape("Oval",.46,-.055,.59,.59,[.07,.15,.25,1])
        shape("Ring",.46,-.055,.54,.54,[.12,.88,.72,1])
        shape("Ring",.46,-.055,.39,.39,[.18,.35,.47,1])
        dot_index=len(ops);shape("Oval",.46,-.322,.08,.08,[.22,1,.80,1])
        shape("Oval",.46,-.055,.13,.13,[.08,.32,.34,1])
        title_index=len(ops);text("OUTTAKE",-.40,-.15,.125,[.93,.98,1,1],"Mona Wide")
        text("M C P   /   S T U D I O   0 1",-.40,-.32,.035,[.25,.93,.78,1],"Montserrat")
        subtitle_index=len(ops);text("Create. Inspect. Refine.",-.40,.035,.051,[.72,.84,.93,1],"Montserrat")
        text("A native, on-demand editing workflow",-.40,.135,.032,[.55,.70,.83,1],"Montserrat")
        text("MCP",.46,-.055,.105,[.92,.99,.99,1],"Archivo Black")
        text("01  /  NATIVE RUST",-.54,.395,.033,[.25,.93,.78,1])
        text("02  /  STDIO",.00,.395,.033,[.75,.85,.95,1])
        text("03  /  LAZY GPU",.54,.395,.033,[.75,.85,.95,1])
        ops.append({"op":"add_marker","at":2,"name":"Review finished composition"})
        r=c.call("edit_batch",{"expected_revision":rev,"operations":ops});rev=r["revision"]
        dot=r["results"][dot_index]["clip_id"];title=r["results"][title_index]["clip_id"];sub=r["results"][subtitle_index]["clip_id"]
        def keys(values):return [{"t":int(t*240000),"v":v,"ease":"Soft"} for t,v in values]
        edits=[
            {"op":"set_animation","id":dot,"property":"x","animation":keys([(0,.46),(1,.73),(2,.46),(3,.19),(4,.46)])},
            {"op":"set_animation","id":dot,"property":"y","animation":keys([(0,-.322),(1,-.055),(2,.212),(3,-.055),(4,-.322)])},
            {"op":"set_animation","id":title,"property":"opacity","animation":keys([(0,0),(0.6,1),(4,1)])},
            {"op":"set_animation","id":title,"property":"y","animation":keys([(0,-.10),(0.6,-.15),(4,-.15)])},
            {"op":"set_animation","id":sub,"property":"opacity","animation":keys([(0.25,0),(1,1),(4,1)])},
        ]
        r=c.call("edit_batch",{"expected_revision":rev,"operations":edits});rev=r["revision"]
        assert c.call("project_validate")["asset_warnings_total"]==0
        c.call("project_save",{"path":"outtake-mcp-motion-study.outtake","expected_revision":rev})
        specs=[("Picture","outtake-mcp-preview.png",960,540,24,2.3,D),("Gif","outtake-mcp-motion.gif",640,360,20,0,D)]
        if args.film:specs.append(("Film","outtake-mcp-demo.mp4",960,540,24,0,D))
        for kind,path,w,h,fps,start,end in specs:
            c.call("render_start",{"expected_revision":rev,"kind":kind,"path":path,"width":w,"height":h,"fps":{"n":fps,"d":1},"start":start,"end":end,"audio_kbit":0,"quality":16})
            deadline=time.monotonic()+180
            while True:
                status=c.call("render_status")
                if status["state"]=="completed":break
                assert time.monotonic()<deadline,status
                time.sleep(.2)
            print(status,flush=True)
        _,preview=c.call("read_preview",{"path":"outtake-mcp-preview.png"},raw=True)
        assert preview["content"][1]["type"]=="image"
        c.finish()
    finally:c.close()
if __name__=="__main__":main()
