"""Whether Seerr learns that something is there once the adapter is asked to follow what arrives: nothing by hand."""
import os,sys,http.server,threading,pathlib,re
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
DATA=pathlib.Path('/tmp/arrived'); RADARR='lscr.io/linuxserver/radarr@sha256:70ac2568d013c5dbdd19c4d44096aa21bf6bd4f72df1c0acbb5a032074b3ca3d'; RKEY='b'*32
plain=lab.up
def up(name,image,port,*env):
    more=['-v',f'{DATA}:/data'] if name!='msvc-seerr' else ['-v','/seerr:/app/config','--add-host','raw.githubusercontent.com:127.0.0.1','--add-host','host.docker.internal:host-gateway']
    lab.sh('docker','rm','-fv',name,ok=False); lab.sh('docker','run','-d','--name',name,'--network',lab.NET,'--memory','1500m',*[x for e in env for x in('-e',e)],*more,'-p',f'127.0.0.1::{port}',image); return lab.at(name,port)
lab.up=up
from lab import *
AT_='http://127.0.0.1:18080'
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'live.py')).read().split("print('=== ROUTE 1")[0]; exec(src)
def ask(op,**body): return call(AT_,'POST',f'/lemonfiber/request.intake/v1/{op}',body,Authorization=f'Bearer {AK}')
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
def adapter(base):
    sh('sudo','mkdir','-p',str(CONF)); sh('sudo','chmod','777',str(CONF)); (CONF/'lemonfiber.key').write_text(AK); (CONF/'upstream.json').write_text(json.dumps({'api_key':KEY})); sh('sudo','chown','-R','1000:1000',str(CONF)); sh('sudo','chmod','755',str(CONF)); sh('sudo','cp','target/release/seerr-adapter','/usr/local/bin/')
    p=subprocess.Popen(['sudo','-u','#1000','/usr/local/bin/seerr-adapter','--listen','127.0.0.1:18080','--upstream',base.removesuffix('/api/v1'),'--configuration',str(CONF)])
    for _ in range(60):
        if call(AT_,'GET','/lemonfiber/adapter/v1/about',Authorization=f'Bearer {AK}')[0]==200: break
        time.sleep(.5)
    return p
sh('sudo','rm','-rf','/seerr',str(CONF)); sh('sudo','mkdir','-p','/seerr'); sh('sudo','chown','1000:1000','/seerr')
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

SONARR=os.environ['SONARR_IMAGE']; sb=up('msvc-sonarr',SONARR,8989,f'SONARR__AUTH__APIKEY={RKEY}','PUID=1000','PGID=1000')
for _ in range(90):
    if call(sb,'GET','/api/v3/system/status',X_Api_Key=RKEY)[0]==200: break
    time.sleep(1)
def T(me,p,body=None): return call(sb,me,'/api/v3'+p,body,X_Api_Key=RKEY)
print('root folder',T('POST','/rootfolder',{'path':'/data/tv'})[0]); sp=T('GET','/qualityprofile')[1][0]
print('target',ask('add_fulfilment_target',target=dict(name='Sonarr',kind='tv',at=dict(host='msvc-sonarr',port=8989,base=''),key=RKEY,profile=dict(id=sp['id'],name=sp['name']),folder='/data/tv')))
SAID={}
def follow(what,ours=None,heard=()):
    r=ask('follow_arrivals',ours=ask('fulfilment_targets')[1] if ours is None else ours,heard=list(heard)); print(what,r); SAID[what]=r[1] if r[0]==200 else {}; return SAID[what]
def started(): return sh('docker','logs','msvc-seerr').count('Starting scheduled job: Jellyfin Full Scan')
def until(n,ok,every=3):
    t=time.time()
    while time.time()-t<n:
        if ok(): return time.time()-t
        time.sleep(every)
    return None
print('=== FOLLOWED'); print('before',libs(),'the list:',sh('sudo','ls','-la','/seerr/anime-list.xml',ok=False)); n=len(TOLD)
f=follow('first'); held('both targets and both libraries are switched on, music is not',sorted(f.get('on',[]))==['Films','Radarr','Series','Sonarr'] and f.get('left')==[],str(f)); print(libs())
t=until(240,lambda:status('movie',603)==5 and status('tv',1399) in(4,5)); held('what was there before is there in Seerr, a film and a series',t is not None,f"{AT[status('movie',603)]} {AT[status('tv',1399)]}"); print('after',t); lately(); time.sleep(5); held('and nobody was told of it',len(TOLD)==n,str(TOLD[n:]))
f=follow('again'); held('a second call switches nothing on and starts no scan',f=={'on':[],'left':[],'besides':[]} and started()==1,f'{f} {started()}')
print('=== WHAT ARRIVES'); o=member(b,'ana',m['pw'])
r=asks(b,o,604); req=r[1].get('id'); print('approve',S(b,'POST',f'/request/{req}/approve')[0])
r=call(b,'POST','/request',{'mediaType':'tv','mediaId':87108,'tvdbId':360893,'seasons':[1]},opener=o); print('asks for a series',r[0],short(r[1])); treq=r[1].get('id'); print('approve',S(b,'POST',f'/request/{treq}/approve')[0])
until(120,lambda:any(x['tmdbId']==604 for x in R('GET','/movie')[1])); until(120,lambda:any(x['tvdbId']==360893 for x in T('GET','/series')[1]))
movie=next((x for x in R('GET','/movie')[1] if x['tmdbId']==604),None); series=next((x for x in T('GET','/series')[1] if x['tvdbId']==360893),None)
held('both requests reached their curators',bool(movie and series),f'{bool(movie)} {bool(series)}'); print('Seerr says',AT[status('movie',604)],AT[status('tv',87108)])
folder=pathlib.Path(movie['path']).name; film(f'movies/{folder}',f'{folder}.mkv')
show=pathlib.Path(series['path']).name
for e in range(1,6): film(f'tv/{show}/Season 01',f'Chernobyl - S01E0{e} - WEBDL-1080p.mkv')
(DATA/f'tv/{show}/tvshow.nfo').write_text('<tvshow><title>Chernobyl</title><tmdbid>87108</tmdbid><uniqueid type="tmdb" default="true">87108</uniqueid><uniqueid type="tvdb">360893</uniqueid></tvshow>')
sh('sudo','chmod','-R','a+rwX',str(DATA)); print('rescans',R('POST','/command',{'name':'RescanMovie','movieId':movie['id']})[0],T('POST','/command',{'name':'RescanSeries','seriesId':series['id']})[0]); time.sleep(10); print('files:',R('GET',f'/movie/{movie["id"]}')[1].get('hasFile'),T('GET',f'/series/{series["id"]}')[1].get('statistics'))
call(m['base'],'POST','/Library/Refresh',Authorization=m['auth']); t0=time.time(); print('the media server after',until(240,lambda:any('Chernobyl' in x[0] for x in items()) and any('Reloaded' in x[0] for x in items())),items())
print('the film after',until(780,lambda:status('movie',604)==5,5)); print('the series after',until(780,lambda:status('tv',87108)==5,5)); time.sleep(8)
held('on its own schedule Seerr finds the film',status('movie',604)==5,AT[status('movie',604)]); held('and the series',status('tv',87108)==5,AT[status('tv',87108)])
for title in ('Matrix Reloaded','Chernobyl'): held(f'and who asked is told: {title}',any('AVAILABLE' in x and 'ana' in x and title in x for _,x in TOLD[n:]),str([x for _,x in TOLD[n:]])[:600])
lately()
print('=== SWITCHED OFF, AND ONE ADDED'); films=next(l for l in S(b,'GET','/settings/jellyfin/library')[1] if l['name']=='Films'); print('off',S(b,'PUT',f'/settings/jellyfin/library/{films["id"]}',{'enabled':False})[0])
film('kids/Totoro (1988)','Totoro (1988).mkv',('movie.nfo','<movie><title>My Neighbor Totoro</title><tmdbid>8392</tmdbid><uniqueid type="tmdb" default="true">8392</uniqueid></movie>')); sh('sudo','chmod','-R','a+rwX',str(DATA))
print('library Kids',call(m['base'],'POST','/Library/VirtualFolders?name=Kids&collectionType=movies&paths=%2Fdata%2Fkids&refreshLibrary=true',{'LibraryOptions':{}},Authorization=m['auth'])[0]); print('there after',until(120,lambda:any('Totoro' in x[0] for x in items())))
f=follow('off'); held('the one switched off stays off and is named, the one added goes on',f.get('on')==['Kids'] and [x['name'] for x in f.get('left',[])]==['Films'],str(f)); print(libs()); held('and one scan more',started()==2,str(started())); held('what the new library held is there',until(240,lambda:status('movie',8392)==5) is not None,AT[status('movie',8392)])
print('=== THE LIST LOST'); a.terminate(); sh('sudo','pkill','-f','seerr-adapter',ok=False); time.sleep(2); sh('sudo','rm',str(CONF/'seen-libraries.json')); a=adapter(b)
f=follow('lost'); held('nothing is switched on and why is said',f.get('on')==[] and [x['name'] for x in f.get('left',[])]==['Films'] and 'lost' in f['left'][0]['why'],str(f)); print(libs())
print('=== ANOTHER MEDIA SERVER'); other=media('emby' if KIND=='jellyfin' else 'jellyfin')
for name,kind,path in(('Films','movies','movies'),('Series','tvshows','tv')): print('library',name,call(other['base'],'POST',f'/Library/VirtualFolders?name={name}&collectionType={kind}&paths=%2Fdata%2F{path}&refreshLibrary=true',{'LibraryOptions':{}},Authorization=other['auth'])[0])
time.sleep(30); print('link',link(other)); print('establish',ask('establish',source=owned(other)))
f=follow('moved'); print(libs()); held('the libraries of the new one are looked in, one switched off at the old one too',all(x[2] for x in libs() if x[0] in('Films','Series')) and len(libs())>=2 and not f.get('left'),f'{f} {libs()}'); lately()
f=follow('moved again'); held('and that settles',f=={'on':[],'left':[],'besides':[]},str(f))
print('BROKEN:',BAD); sh('sudo','pkill','-f','seerr-adapter',ok=False); sys.exit(1 if BAD else 0)
