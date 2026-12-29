"""Whether reporting a changed folder, rather than a look or a refresh, gives a series its season, and what it writes."""
import os,sys,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
DATA=pathlib.Path('/tmp/seasons'); lab.JF=sys.argv[1]
def up(name,image,port,*env):
    lab.sh('docker','rm','-fv',name,ok=False); lab.sh('docker','run','-d','--name',name,'--network',lab.NET,'-v',f'{DATA}:/data','-p',f'127.0.0.1::{port}',image); return lab.at(name,port)
lab.up=up
from lab import *
SRC='/tmp/one.mkv'; sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=150:size=640x360:rate=5','-c:v','libx264','-preset','ultrafast',SRC)
def show(root,name,season,eps,nfo=None):
    d=DATA/root/name/season; d.mkdir(parents=True,exist_ok=True)
    if nfo: (DATA/root/name/'tvshow.nfo').write_text(f'<tvshow><title>{nfo[0]}</title><tmdbid>{nfo[1]}</tmdbid><uniqueid type="tmdb" default="true">{nfo[1]}</uniqueid></tvshow>')
    for e in eps: sh('cp',SRC,str(d/f'{name} S01E0{e}.mkv'))
    sh('sudo','chmod','-R','a+rwX',str(DATA))
sh('docker','network','create',NET,ok=False)
for r in('still','plain'): show(r,'Game of Thrones','Season 01',[1],('Game of Thrones',1399)); 
m=media('jellyfin'); print('JELLYFIN',call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for r,saves in(('still',True),('plain',False)): print('library',r,call(m['base'],'POST',f'/Library/VirtualFolders?name={r}&collectionType=tvshows&paths=%2Fdata%2F{r}&refreshLibrary=true',{'LibraryOptions':{'EnableRealtimeMonitor':False,'SaveLocalMetadata':saves,'MetadataSavers':['Nfo'] if saves else []}},Authorization=m['auth'])[0])
def held(when):
    for s in sorted(call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[]),key=lambda s:s.get('Path') or ''):
        se=call(m['base'],'GET',f'/Shows/{s["Id"]}/Seasons',Authorization=m['auth'])[1].get('Items',[]); ep=call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Episode&ParentId={s["Id"]}',Authorization=m['auth'])[1].get('Items',[])
        print(f'{when:34}',s.get('Path'),'SEASONS',[(x['Name'],x.get('IndexNumber'),x.get('LocationType')) for x in se],'EPISODES',[(x.get('ParentIndexNumber'),x.get('IndexNumber'),bool(x.get('SeasonId'))) for x in ep],flush=True)

def look(): return call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]
def idle():
    for _ in range(90):
        if all(t['State']=='Idle' for t in call(m['base'],'GET','/ScheduledTasks',Authorization=m['auth'])[1] if t.get('Key')=='RefreshLibrary'): return
        time.sleep(1)
time.sleep(5); idle(); time.sleep(5); held('made')
print('SCHEDULE',[(t['Name'],t['Triggers']) for t in call(m['base'],'GET','/ScheduledTasks',Authorization=m['auth'])[1] if t.get('Key')=='RefreshLibrary'])
import hashlib
def series(): return {pathlib.Path(x['Path']).name:x['Id'] for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[])}
def has(n):
    i=series().get(n); return None if not i else tuple(len(call(m['base'],'GET',f'/Shows/{i}/{k}',Authorization=m['auth'])[1].get('Items',[])) for k in('Seasons','Episodes'))
def files(r,n): return {str(f.relative_to(DATA/r/n)):(hashlib.sha256(f.read_bytes()).hexdigest()[:10],f.stat().st_mtime_ns) for f in sorted((DATA/r/n).rglob('*')) if f.is_file()}
def report(path): return call(m['base'],'POST','/Library/Media/Updated',{'Updates':[{'Path':path,'UpdateType':'Created'}]},Authorization=m['auth'])[0]
def followed(n,label,r,secs=180):
    t=time.time()
    while time.time()-t<secs and has(n)!=(1,2): time.sleep(2)
    print('CAME',n,label,r,'|',has(n),'after %.0f s'%(time.time()-t),flush=True)
for r,n in(('still','Fargo'),('plain','Lost')): show(r,n,'Season 01',[1,2]); followed(n,f'library folder reported, in {r}',report(f'/data/{r}'))
for r,n in(('still','Chernobyl'),('plain','Severance')): show(r,n,'Season 01',[1,2]); followed(n,f'series folder reported, in {r}',report(f'/data/{r}/{n}'))
show('still','Succession','Season 01',[1,2]); show('still','Andor','Season 01',[1,2]); print('look',look()); time.sleep(3); idle(); time.sleep(20); print('AFTER A LOOK',{n:has(n) for n in('Succession','Andor')})
sh('sudo','chmod','-R','a+rwX',str(DATA))
for n in('Succession','Andor'):
    f=DATA/'still'/n/'Season 01'/'season.nfo'
    if f.exists(): f.write_text(f.read_text().replace('<title>','<title>My own '))
was={n:files('still',n) for n in('Succession','Andor')}
for n,p in(('Succession','/data/still/Succession'),('Andor','/data/still')):
    followed(n,'after a look, reported '+p,report(p)); time.sleep(20); sh('sudo','chmod','-R','a+rX',str(DATA)); now=files('still',n); f=DATA/'still'/n/'Season 01'/'season.nfo'
    print('WROTE',n,[k for k in now if now[k]!=was[n].get(k)],'title by hand','kept' if f.exists() and '<title>My own ' in f.read_text() else 'LOST or no file')
