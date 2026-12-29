"""Whether asking Jellyfin to look at one series again gives it its season, and which way of asking does."""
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
    sh('chmod','-R','a+rwX',str(DATA))
sh('docker','network','create',NET,ok=False)
for r in('still',): show(r,'Game of Thrones','Season 01',[1],('Game of Thrones',1399)); 
m=media('jellyfin'); print('JELLYFIN',call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for r,on in(('still',False),): print('library',r,call(m['base'],'POST',f'/Library/VirtualFolders?name={r}&collectionType=tvshows&paths=%2Fdata%2F{r}&refreshLibrary=true',{'LibraryOptions':{'EnableRealtimeMonitor':on}},Authorization=m['auth'])[0])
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
WAYS={'Chernobyl':'?Recursive=true','Severance':'','Dark':'?Recursive=true&MetadataRefreshMode=Default&ImageRefreshMode=Default','Andor':'?Recursive=true&MetadataRefreshMode=FullRefresh&ImageRefreshMode=Default&ReplaceAllMetadata=false&ReplaceAllImages=false','Fargo':None}
for n in WAYS: show('still',n,'Season 01',[1,2])
print('look',look()); time.sleep(3); idle(); time.sleep(10); held('after one look')
def series(): return {i['Name']:i['Id'] for i in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series',Authorization=m['auth'])[1].get('Items',[])}
def both(when):
    every=call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Episode&Fields=Path,ParentId',Authorization=m['auth'])[1].get('Items',[])
    for n,i in series().items(): print(when,n,'under it:',call(m['base'],'GET',f'/Items?ParentId={i}&Recursive=true&IncludeItemTypes=Episode&IsMissing=false&Limit=0',Authorization=m['auth'])[1].get('TotalRecordCount'),'| in all, on its path:',sum(f'/{n}/' in (e.get('Path') or '') for e in every),'| naming it:',sum(e.get('SeriesId')==i for e in every),'| ChildCount',next((x.get('ChildCount') for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series&Fields=ChildCount',Authorization=m['auth'])[1].get('Items',[]) if x['Id']==i),None),flush=True)
both('COUNT after one look'); ids=series()
def has(i): return len(call(m['base'],'GET',f'/Shows/{i}/Seasons',Authorization=m['auth'])[1].get('Items',[])),len(call(m['base'],'GET',f'/Shows/{i}/Episodes',Authorization=m['auth'])[1].get('Items',[]))
for n,way in WAYS.items():
    if way is None: continue
    i=ids.get(n); print('ASK',n,way or '(nothing said)',call(m['base'],'POST',f'/Items/{i}/Refresh{way}',Authorization=m['auth'])[0]); t=time.time()
    while time.time()-t<60 and has(i)!=(1,2): time.sleep(1)
    print('  ',n,'seasons, episodes',has(i),'after %.0f s'%(time.time()-t),flush=True)
both('COUNT after asking'); held('after asking one by one'); i=ids.get('Fargo'); print('the one nobody asked for',has(i))
show('still','Lost','Season 01',[1,2]); show('still','Lost','Season 02',[]); print('ASK the library folder',end=' ')
folder=next(v['ItemId'] for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1] if v['Name']=='still'); print(call(m['base'],'POST',f'/Items/{folder}/Refresh?Recursive=true',Authorization=m['auth'])[0]); time.sleep(40); held('after asking the library itself')
o=subprocess.run(['docker','logs','msvc-jf'],capture_output=True,text=True); print('LOG',*[l[:260] for l in (o.stdout+o.stderr).splitlines() if 'eason' in l or 'ERR' in l][-30:],sep='\n')
