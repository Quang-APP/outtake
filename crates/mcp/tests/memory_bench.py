#!/usr/bin/env python3
"""Measure actual MCP broker and native worker RSS and deterministic outputs (Linux).
Usage: python memory_bench.py /path/to/outtake-mcp /dedicated/test-directory report.json
Requires system FFmpeg only to create a synthetic 1080p30 diagnostic asset.
"""
import pathlib,sys,threading,time,json,subprocess,hashlib,os
from collections import defaultdict
from stdio_smoke import Client,idle_measure

def status(pid):
 try:
  d={l.split(':')[0]:l.split(':')[1].strip().split()[0] for l in pathlib.Path(f'/proc/{pid}/status').read_text().splitlines() if ':' in l and l.split(':')[0] in ('VmRSS','VmHWM','RssAnon','RssFile','Threads')}
  return {k:int(v) for k,v in d.items()}
 except (OSError,ValueError):return {}
def children(pid):
 found=set()
 try:
  for t in pathlib.Path(f'/proc/{pid}/task').iterdir():
   try:found.update(int(x) for x in (t/'children').read_text().split())
   except OSError:pass
 except OSError:pass
 # Some constrained Linux kernels hide task/children. PPid gives direct parent reliably.
 for q in pathlib.Path('/proc').iterdir():
  if q.name.isdigit():
   try:
    pp=int(next(l.split()[1] for l in (q/'status').read_text().splitlines() if l.startswith('PPid:')))
    if pp==pid:found.add(int(q.name))
   except (OSError,StopIteration,ValueError):pass
 return found
def main():
 exe=pathlib.Path(sys.argv[1]).resolve();root=pathlib.Path(sys.argv[2]).resolve();report=pathlib.Path(sys.argv[3]);root.mkdir(parents=True,exist_ok=True)
 if not (root/'diagnostic.mp4').exists():
  subprocess.run(['ffmpeg','-hide_banner','-loglevel','error','-f','lavfi','-i','testsrc2=size=1920x1080:rate=30:duration=6','-f','lavfi','-i','sine=frequency=440:sample_rate=48000:duration=6','-c:v','libx264','-preset','fast','-crf','18','-threads','2','-c:a','aac','-b:a','128k','-shortest',str(root/'diagnostic.mp4')],check=True)
 c=Client(exe,root);rows=[]
 def record(label,action):
  end=threading.Event();peaks=defaultdict(int);samples=0;start=time.monotonic()
  def watch():
   nonlocal samples
   while not end.is_set():
    p=status(c.p.pid);kids=children(c.p.pid);total=p.get('VmRSS',0);peaks['broker_rss']=max(peaks['broker_rss'],total)
    for i in kids:
     a=status(i);total+=a.get('VmRSS',0);peaks['worker_rss']=max(peaks['worker_rss'],a.get('VmRSS',0));peaks['worker_threads']=max(peaks['worker_threads'],a.get('Threads',0));peaks['worker_anon']=max(peaks['worker_anon'],a.get('RssAnon',0));peaks['worker_file']=max(peaks['worker_file'],a.get('RssFile',0))
    peaks['tree_rss']=max(peaks['tree_rss'],total);samples+=1;time.sleep(.01)
  t=threading.Thread(target=watch);t.start()
  try:r=action()
  finally:end.set();t.join()
  time.sleep(.1);assert not children(c.p.pid),f'Worker process retained after {label}';row={'stage':label,'elapsed':round(time.monotonic()-start,3),'peak_kib':dict(peaks),'broker_idle':status(c.p.pid),'children':list(children(c.p.pid)),'result':r,'samples':samples};rows.append(row);print(json.dumps(row),flush=True);return r
 def render(path,kind,seconds,rev,w=1920,h=1080):
  dest=root/path
  if dest.exists():raise FileExistsError(f'Refusing to overwrite {dest}; choose a different report filename')
  c.call('render_start',{'path':path,'kind':kind,'expected_revision':rev,'start':0,'end':seconds,'width':w,'height':h,'fps':{'n':30,'d':1},'audio_kbit':192,'quality':16})
  while True:
   r=c.call('render_status')
   if r['state']=='completed':break
   assert r['state'] not in ['failed','cancelled'],r;time.sleep(.1)
  assert dest.exists();return {'status':r,'file_bytes':dest.stat().st_size,'sha256':hashlib.sha256(dest.read_bytes()).hexdigest()}
 try:
  assert not children(c.p.pid)
  rows.append({'stage':'idle initial','measure':idle_measure(c),'children':list(children(c.p.pid))});print(rows[-1],flush=True);assert rows[-1]['measure'].get('rss_kib',0)<64*1024,rows[-1]
  p=c.call('project_create',{'name':'Diagnostic','width':1920,'height':1080,'fps':{'n':30,'d':1}});rev=p['revision']
  m=record('probe and import',lambda:c.call('asset_import',{'path':'diagnostic.mp4','expected_revision':rev}));rev=m['revision'];rev=c.call('edit_batch',{'expected_revision':rev,'operations':[{'op':'place_media','media_id':m['media_id'],'at':0,'track_id':1}]})['revision']
  c.call('project_save',{'path':f'fixture-{time.time_ns()}.outtake','expected_revision':rev})
  record('1080p still',lambda:render(f'{report.stem}-preview.png','Picture',1,rev))
  record('1080p30 film first',lambda:render(f'{report.stem}-film.mp4','Film',6,rev))
  record('1080p30 film repeat',lambda:render(f'{report.stem}-film-repeat.mp4','Film',6,rev))
  record('audio-only',lambda:render(f'{report.stem}-sound.wav','Sound',6,rev))
  c.call('project_close',{'discard':True})
  p=c.call('project_create',{'name':'Diagnostic multi-source','width':1920,'height':1080,'fps':{'n':30,'d':1}});rev=p['revision'];ops=[]
  for i in range(10):
   f=root/f'diagnostic-{i}.mp4'
   if not f.exists():os.link(root/'diagnostic.mp4',f)
   m=c.call('asset_import',{'path':f.name,'expected_revision':rev});rev=m['revision'];ops.append({'op':'place_media','media_id':m['media_id'],'at':i,'track_id':1,'source_start':0,'source_end':1})
  rev=c.call('edit_batch',{'expected_revision':rev,'operations':ops})['revision']
  record('1080p30 ten sequential sources',lambda:render(f'{report.stem}-multi.mp4','Film',10,rev))
  assert not children(c.p.pid)
  rows.append({'stage':'idle final','measure':idle_measure(c),'children':list(children(c.p.pid))});print(rows[-1],flush=True);assert rows[-1]['measure'].get('rss_kib',0)<64*1024,rows[-1];c.finish()
 finally:c.close();report.write_text(json.dumps(rows,indent=2))
if __name__=='__main__':main()
