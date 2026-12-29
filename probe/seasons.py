"""When Jellyfin holds a season for a series that arrives: after one look through the library, after two, and with the folders watched."""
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
for r in('still','watched'): show(r,'Game of Thrones','Season 01',[1],('Game of Thrones',1399)); 
m=media('jellyfin'); print('JELLYFIN',call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for r,on in(('still',False),('watched',True)): print('library',r,call(m['base'],'POST',f'/Library/VirtualFolders?name={r}&collectionType=tvshows&paths=%2Fdata%2F{r}&refreshLibrary=true',{'LibraryOptions':{'EnableRealtimeMonitor':on}},Authorization=m['auth'])[0])
def held(when):
    for s in sorted(call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[]),key=lambda s:s.get('Path') or ''):
        se=call(m['base'],'GET',f'/Shows/{s["Id"]}/Seasons',Authorization=m['auth'])[1].get('Items',[]); ep=call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Episode&ParentId={s["Id"]}',Authorization=m['auth'])[1].get('Items',[])
        print(f'{when:34}',s.get('Path'),'SEASONS',[(x['Name'],x.get('IndexNumber'),x.get('LocationType')) for x in se],'EPISODES',[(x.get('ParentIndexNumber'),x.get('IndexNumber'),bool(x.get('SeasonId'))) for x in ep],flush=True)
for t in(10,30,60): time.sleep(10 if t==10 else 20 if t==30 else 30); held(f'before anything arrives, {t} s')
for r in('still','watched'):
    show(r,'Chernobyl','Season 01',[1,2,3],('Chernobyl',87108)); show(r,'Severance','Season 01',[1,2,3])
time.sleep(100); held('arrived, nobody asked, 100 s')
def look(): return call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]
for n in(1,2,3):
    look()
    for t in(20,60): time.sleep(20 if t==20 else 40); held(f'look {n} through the library, {t} s')
for r in('still','watched'): show(r,'Severance','Season 01',[4])
time.sleep(90); held('one more episode, 90 s'); look(); time.sleep(40); held('and a look, 40 s')
o=subprocess.run(['docker','logs','msvc-jf'],capture_output=True,text=True); print('LOG',*[l[:260] for l in (o.stdout+o.stderr).splitlines() if 'eason' in l or 'ERR' in l][-40:],sep='\n')
