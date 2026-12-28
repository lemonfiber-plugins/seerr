"""Whether Seerr learns that something is there: as the adapter sets it up, and with what it lacks put in by hand."""
import os,sys,http.server,threading,pathlib,re
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
DATA=pathlib.Path('/tmp/arrived'); RADARR='lscr.io/linuxserver/radarr@sha256:70ac2568d013c5dbdd19c4d44096aa21bf6bd4f72df1c0acbb5a032074b3ca3d'; RKEY='b'*32
plain=lab.up
def up(name,image,port,*env):
    more=['-v',f'{DATA}:/data'] if name!='msvc-seerr' else ['--add-host','raw.githubusercontent.com:127.0.0.1','--add-host','host.docker.internal:host-gateway']
    lab.sh('docker','rm','-fv',name,ok=False); lab.sh('docker','run','-d','--name',name,'--network',lab.NET,'--memory','1500m',*[x for e in env for x in('-e',e)],*more,'-p',f'127.0.0.1::{port}',image); return lab.at(name,port)
lab.up=up
from lab import *
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'live.py')).read().split("print('=== ROUTE 1")[0]; exec(src)
KIND=sys.argv[1]; TOLD=[]
class Hook(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def do_POST(self):
        b=self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode(); TOLD.append((time.time(),b)); self.send_response(200); self.send_header('Content-Length','0'); self.end_headers()
threading.Thread(target=http.server.ThreadingHTTPServer(('0.0.0.0',18099),Hook).serve_forever,daemon=True).start()
def film(folder,file,nfo=None):
    d=DATA/folder; d.mkdir(parents=True,exist_ok=True)
    sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=150:size=640x360:rate=5','-f','lavfi','-i','anullsrc=r=22050:cl=mono','-shortest','-c:v','libx264','-preset','ultrafast','-c:a','aac',str(d/file))
    if nfo: (d/nfo[0]).write_text(nfo[1])
sh('docker','rm','-fv','msvc-radarr',ok=False); gone(); sh('docker','network','create',NET)
film('movies/The Matrix (1999)','The Matrix (1999).mkv',('movie.nfo','<movie><title>The Matrix</title><tmdbid>603</tmdbid><uniqueid type="tmdb" default="true">603</uniqueid></movie>'))
film('tv/Game of Thrones/Season 01','Game of Thrones S01E01.mkv'); (DATA/'tv/Game of Thrones/tvshow.nfo').write_text('<tvshow><title>Game of Thrones</title><tmdbid>1399</tmdbid><uniqueid type="tmdb" default="true">1399</uniqueid><uniqueid type="tvdb">121361</uniqueid></tvshow>')
film('music/Somebody','Song.mkv'); sh('chmod','-R','a+rwX',str(DATA))
m=media(KIND)
for name,kind,path in(('Films','movies','movies'),('Series','tvshows','tv'),('Music','music','music')):
    r=call(m['base'],'POST',f'/Library/VirtualFolders?name={name}&collectionType={kind}&paths=%2Fdata%2F{path}&refreshLibrary=true',{'LibraryOptions':{}},Authorization=m['auth']); print('library',name,r[0],str(r[1])[:120])
def items(): return [(i['Name'],i['Type'],i.get('ProviderIds')) for i in (call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Movie,Series,Episode&Fields=ProviderIds&api_key='+m['key'])[1] or {}).get('Items',[])] if isinstance(call(m['base'],'GET','/Items?Recursive=true&api_key='+m['key'])[1],dict) else []
for _ in range(90):
    if len(items())>=3 and all(x[2] for x in items()): break
    time.sleep(2)
print('the media server holds',items())
b=seerr(); a=adapter(b); set_up(b,m); ask('link_members',members=[m['ana']])
rb=up('msvc-radarr',RADARR,7878,f'RADARR__AUTH__APIKEY={RKEY}','PUID=1000','PGID=1000')
for _ in range(90):
    if call(rb,'GET','/api/v3/system/status',X_Api_Key=RKEY)[0]==200: break
    time.sleep(1)
def R(me,p,body=None): return call(rb,me,'/api/v3'+p,body,X_Api_Key=RKEY)
sh('chmod','-R','a+rwX',str(DATA)); print('root folder',R('POST','/rootfolder',{'path':'/data/movies'})[0]); prof=R('GET','/qualityprofile')[1][0]
r=ask('add_fulfilment_target',target=dict(name='Radarr',kind='movies',at=dict(host='msvc-radarr',port=7878,base=''),key=RKEY,profile=dict(id=prof['id'],name=prof['name']),folder='/data/movies')); print('target',r)
r=S(b,'POST','/settings/notifications/webhook',{'enabled':True,'types':4094,'embedPoster':False,'options':{'webhookUrl':'http://host.docker.internal:18099/','jsonPayload':'{"what":"{{notification_type}}","about":"{{subject}}","whose":"{{requestedBy_username}}","to":"{{notifyuser_username}}"}'}}); print('hook',r[0],str(r[1])[:120])
def status(kind,i): return ((S(b,'GET',f'/{kind}/{i}')[1] or {}).get('mediaInfo') or {}).get('status')
def scan(*jobs):
    for j in jobs:
        S(b,'POST',f'/settings/jobs/{j}/run'); time.sleep(3)
        for _ in range(60):
            if not next(x for x in S(b,'GET','/settings/jobs')[1] if x['id']==j).get('running'): break
            time.sleep(2)
def lately(n=14): print('\n'.join('   '+l for l in re.sub(r'\x1b\[[0-9;]*m','',sh('docker','logs','msvc-seerr')).splitlines() if re.search('Sync|Scan|Anime|interrupted',l))[-1800:])
def libs(): return [(l['name'],l['type'],l['enabled']) for l in S(b,'GET','/settings/jellyfin/library')[1]]
AT={None:'unknown',1:'unknown',2:'pending',3:'processing',4:'partly there',5:'THERE',6:'blocked',7:'deleted'}
print('=== TODAY, as our adapter sets it up'); print('libraries in Seerr',libs()); print('radarr in Seerr, syncEnabled:',[t.get('syncEnabled') for t in S(b,'GET','/settings/radarr')[1]])
scan('jellyfin-full-scan','radarr-scan'); print('The Matrix, in the library since before Seerr:',AT[status('movie',603)],'| the series:',AT[status('tv',1399)]); lately(); today=(status('movie',603),status('tv',1399))
print('=== AN EMPTY LIST'); 
def listed(text,when):
    f=pathlib.Path('/tmp/anime-list.xml'); f.write_text(text); os.utime(f,(when,when)); f.chmod(0o644); sh('docker','cp',str(f),'msvc-seerr:/app/config/anime-list.xml')
FUTURE=4070908800
listed('<?xml version="1.0"?>\n<anime-list></anime-list>\n',FUTURE); scan('jellyfin-full-scan'); lately()
print('=== THE CURE, by hand'); listed('<?xml version="1.0"?>\n<anime-list><anime anidbid="0"/></anime-list>\n',FUTURE); print(sh('docker','exec','msvc-seerr','ls','-la','/app/config/anime-list.xml',ok=False))
print('sync',S(b,'POST','/settings/jellyfin/library/sync')[0],libs())
for l in S(b,'GET','/settings/jellyfin/library')[1]:
    if l['type'] in('movie','show'): print('on',l['name'],S(b,'PUT',f'/settings/jellyfin/library/{l["id"]}',{'enabled':True})[0])
for t in S(b,'GET','/settings/radarr')[1]: i=t.pop('id'); print('syncEnabled',S(b,'PUT',f'/settings/radarr/{i}',dict(t,syncEnabled=True))[0])
n=len(TOLD); t0=time.time(); scan('jellyfin-full-scan'); print('full scan took %.0f s'%(time.time()-t0)); lately()
held('a film there before anybody asked is there in Seerr',status('movie',603)==5,AT[status('movie',603)]); held('and so is the series, as far as it is',status('tv',1399) in(4,5),AT[status('tv',1399)]); time.sleep(5); held('and nobody was told anything about them',len(TOLD)==n,str(TOLD[n:]))
o=member(b,'ana',m['pw']); r=call(b,'POST','/request',{'mediaType':'movie','mediaId':603},opener=o); print('asking for what is there already:',r[0],str(r[1])[:160])
print('=== ONE THAT ARRIVES through Radarr'); r=asks(b,o,604); req=r[1].get('id'); print('approve',S(b,'POST',f'/request/{req}/approve')[0])
for _ in range(40):
    if any(x['tmdbId']==604 for x in R('GET','/movie')[1]): break
    time.sleep(3)
movie=next((x for x in R('GET','/movie')[1] if x['tmdbId']==604),None); held('her request reached Radarr',bool(movie)); print('Seerr says',AT[status('movie',604)])
folder=pathlib.Path(movie['path']).name; film(f'movies/{folder}',f'{folder}.mkv'); sh('chmod','-R','a+rwX',str(DATA)); print('rescan',R('POST','/command',{'name':'RescanMovie','movieId':movie['id']})[0])
for _ in range(30):
    if R('GET',f'/movie/{movie["id"]}')[1].get('hasFile'): break
    time.sleep(2)
print('watching its folders:',[(v.get('Name'),(v.get('LibraryOptions') or {}).get('EnableRealtimeMonitor')) for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]]); print('Radarr has the file:',R('GET',f'/movie/{movie["id"]}')[1].get('hasFile')); t0=time.time()
while time.time()-t0<240 and not any('Reloaded' in x[0] for x in items()): time.sleep(3)
print('UNASKED the media server','found it after %.0f s'%(time.time()-t0) if any('Reloaded' in x[0] for x in items()) else 'had not found it after 240 s'); call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])
for _ in range(60):
    if any('Reloaded' in x[0] for x in items()): break
    time.sleep(2)
t0=time.time(); print('the media server has it, now waiting on Seerr\'s own schedule, from',time.strftime('%H:%M:%S'),items())
while time.time()-t0<780 and status('movie',604)!=5: time.sleep(5)
t=time.time()-t0; held('on its own schedule Seerr finds that it is there',status('movie',604)==5,AT[status('movie',604)]); print('AFTER %.0f s'%t); time.sleep(8)
q=S(b,'GET',f'/request/{req}')[1]; print('request',q.get('status'),'media',(q.get('media') or {}).get('status')); print('TOLD',[x for _,x in TOLD[n:]]); held('and who asked is told that it is there',any('AVAILABLE' in x and 'ana' in x for _,x in TOLD[n:]),str(TOLD[n:])[:400]); lately()
print('the series at the end:',AT[status('tv',1399)]); print('TODAY was',[AT[x] for x in today]); print('BROKEN:',BAD); a.terminate(); sys.exit(1 if BAD else 0)
