"""Which way of reading a series again gives back the season of one whose key its database lost."""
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
import sqlite3
LIGHT='?Recursive=false&MetadataRefreshMode=None&ImageRefreshMode=None&ReplaceAllMetadata=false&ReplaceAllImages=false'
DEEP=LIGHT.replace('Recursive=false','Recursive=true'); FULL='?Recursive=true&MetadataRefreshMode=FullRefresh&ImageRefreshMode=Default&ReplaceAllMetadata=false&ReplaceAllImages=false'
CASES={'Fargo':('seasons',LIGHT),'Lost':('seasons',DEEP),'Chernobyl':('seasons',FULL),'Succession':('both',LIGHT),'Severance':('both',DEEP),'Andor':('both',FULL)}
for n in CASES: show('still',n,'Season 01',[1,2])
for _ in range(2): print('look',look()); time.sleep(3); idle(); time.sleep(15)
def series(): return {pathlib.Path(x['Path']).name:x for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path,ChildCount',Authorization=m['auth'])[1].get('Items',[])}
def total(q): return call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Episode&'+q,Authorization=m['auth'])[1]
def state(n):
    x=series()[n]; i=x['Id']; return dict(ChildCount=x.get('ChildCount'),seasons=len(call(m['base'],'GET',f'/Shows/{i}/Seasons',Authorization=m['auth'])[1].get('Items',[])),filed=total(f'ParentId={i}&Limit=0').get('TotalRecordCount'),naming=sum(e.get('SeriesId')==i for e in total('Limit=1000').get('Items',[])))
print('WHOLE',{n:state(n) for n in CASES}); IDS={n:x['Id'] for n,x in series().items()}
sh('docker','stop','msvc-jf'); found=[l.split()[-1] for l in sh('docker','diff','msvc-jf',ok=False).splitlines() if l.endswith('.db')]; print('DB',found)
os.makedirs('/tmp/jfdb',exist_ok=True); sh('docker','cp','msvc-jf:/config/data/.','/tmp/jfdb'); sh('sudo','chmod','-R','a+rwX','/tmp/jfdb')
p=next(pathlib.Path('/tmp/jfdb').glob('jellyfin.db')); d=sqlite3.connect(p); cols=[c[1] for c in d.execute('pragma table_info(BaseItems)')]; print('COLUMNS',[c for c in cols if 'Key' in c or 'Series' in c or 'Season' in c])
for t,n,k in d.execute("select Type,SeriesName,SeriesPresentationUniqueKey from BaseItems where Type like '%Season' or Type like '%Episode'").fetchall()[:6]: print('ROW',t.split('.')[-1],n,k)
for n,(which,_way) in CASES.items():
    kinds="Type like '%Season'" if which=='seasons' else "(Type like '%Season' or Type like '%Episode')"
    print('BLANKED',n,which,d.execute(f"update BaseItems set SeriesPresentationUniqueKey=NULL where {kinds} and Path like ?",(f'/data/still/{n}/%',)).rowcount)
d.commit(); d.execute('pragma wal_checkpoint(truncate)'); d.close()
sh('docker','cp','/tmp/jfdb/.','msvc-jf:/config/data/'); sh('docker','start','msvc-jf'); m['base']=lab.at('msvc-jf',8096)
for _ in range(120):
    if call(m['base'],'GET','/System/Info/Public',timeout=5)[0]==200 and call(m['base'],'GET','/Users/Me',Authorization=m['auth'],timeout=5)[0]==200: break
    time.sleep(1)
time.sleep(5); print('BROKEN',{n:state(n) for n in CASES})
for n,(which,way) in CASES.items():
    r=call(m['base'],'POST',f'/Items/{IDS[n]}/Refresh{way}',Authorization=m['auth'])[0]; t=time.time()
    while time.time()-t<45 and not (state(n)['seasons'] and state(n)['ChildCount']): time.sleep(1)
    print('MENDED',n,which,'light' if way==LIGHT else 'light, everything under it' if way==DEEP else 'full',r,'after %.0f s'%(time.time()-t),state(n),flush=True)
