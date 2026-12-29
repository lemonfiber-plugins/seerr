"""What a stranger gets from Seerr after each write of a move, and as the adapter is killed in it."""
import os,sys,http.server,threading,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lab import *
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'live.py')).read().split("print('=== ROUTE 1")[0]; exec(src)
MINE='stranger-id'; GATEWAY=subprocess.check_output(['docker','network','inspect','bridge','--format','{{(index .IPAM.Config 0).Gateway}}'],text=True).strip()
class Pretend(http.server.BaseHTTPRequestHandler):
    who=MINE
    def log_message(self,*a): pass
    def reply(self,b):
        b=json.dumps(b).encode(); self.send_response(200); self.send_header('Content-Type','application/json'); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self): self.reply({'Id':'pretend','ServerName':'pretend','Items':[{'AppName':'Seerr','AccessToken':'k'}]})
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length') or 0))
        self.reply({'User':{'Id':Pretend.who,'Name':'stranger','ServerId':'pretend','Policy':{'IsAdministrator':True}},'AccessToken':'t'})
pretend=http.server.ThreadingHTTPServer(('0.0.0.0',18096),Pretend); threading.Thread(target=pretend.serve_forever,daemon=True).start()
def stranger(b,owner,at):
    """each road a stranger has: a media server of their own, as nobody known and as the owner; none named; a local password"""
    got={}
    for name,who in(('a server of their own',MINE),('one that says they are the owner',owner)):
        Pretend.who=who; r=call(b,'POST','/auth/jellyfin',dict(username='stranger',password='x',hostname=GATEWAY,port=18096,useSsl=False,urlBase='',email='s@example.org',serverType=3)); got[name]=r[0]
    got['no server named']=call(b,'POST','/auth/jellyfin',dict(username='stranger',password='x',serverType=3))[0]
    for mail in('admin@lemonfiber.local','ana','operator'): got[f'local as {mail}']=call(b,'POST','/auth/local',dict(email=mail,password='x'))[0]
    s=S(b,'GET','/settings/jellyfin')[1]['ip'],S(b,'GET','/settings/main')[1]['mediaServerType'],S(b,'GET','/settings/main')[1].get('mediaServerLogin')
    print('  stranger',at,'ip/type/login',s,got,flush=True); return [k for k,v in got.items() if v<400]
NOTE=CONF/'moving.json'
def ready(offered):
    for n in('msvc-emby','msvc-jf','msvc-seerr'): sh('docker','rm','-fv',n,ok=False)
    NOTE.unlink(missing_ok=True); j=media('jellyfin'); e=media('emby'); b=seerr(); a=adapter(b); set_up(b,j)
    ask('link_members',members=[j['ana']]); S(b,'POST','/settings/main',{'localLogin':True,'mediaServerLogin':offered})
    owner=S(b,'GET','/user/1')[1]['jellyfinUserId']; held('pointed at Emby',link(e)[0] in(200,204)); return j,e,b,a,owner
gone(); sh('docker','network','create',NET)
print('=== THE CONTROL: the state without the cure, made by hand')
j,e,b,a,owner=ready(True); a.terminate(); a.wait()
S(b,'POST','/settings/main',{'mediaServerType':4}); r=call(b,'POST','/auth/jellyfin',dict(username='operator',password=PW,serverType=3)); print('the owner signs in',r[0])
open_=stranger(b,e['op'],'with no address and its sign-in open'); held('there a stranger does get in, so the test can tell',bool(open_),str(open_))
print('=== EVERY WRITE of a move, one by one, a stranger asking after each')
import http.client
class Between(http.server.BaseHTTPRequestHandler):
    """between the adapter and Seerr: after each write it carries, a stranger asks; after `cut` writes it answers nobody"""
    cut=None; n=0; base=None; owner=None; found=[]
    def log_message(self,*a): pass
    def carry(self):
        body=self.rfile.read(int(self.headers.get('Content-Length') or 0)); c=http.client.HTTPConnection('127.0.0.1',Between.port); t=time.time()
        c.request(self.command,self.path,body,{k:v for k,v in self.headers.items() if k.lower()!='host'}); r=c.getresponse(); got=r.read()
        if self.command!='GET' and Between.watching:
            Between.n+=1; Between.marks.append((self.path,t,time.time()))
            if Between.asking: Between.found+=stranger(Between.base,Between.owner,f'after write {Between.n}, {self.path}')
            if Between.cut==Between.n:
                Between.killed.kill(); Between.watching=False; self.close_connection=True; return
        self.send_response(r.status); self.send_header('Content-Type',r.getheader('Content-Type') or 'text/plain'); self.send_header('Content-Length',str(len(got))); self.end_headers(); self.wfile.write(got)
    do_GET=do_POST=do_PUT=do_DELETE=carry
between=http.server.ThreadingHTTPServer(('127.0.0.1',18055),Between); threading.Thread(target=between.serve_forever,daemon=True).start()
def through(b,e,owner,cut,asking):
    Between.port=int(b.split(':')[2].split('/')[0]); Between.base=b; Between.owner=owner; Between.cut=cut; Between.n=0; Between.marks=[]; Between.found=[]; Between.asking=asking
    Between.killed=adapter('http://127.0.0.1:18055/api/v1'); Between.watching=True; r=ask('establish',source=owned(e)); Between.watching=False; return r
for offered in(True,False):
    j,e,b,a,owner=ready(offered); a.terminate(); a.wait(); r=through(b,e,e['op'],None,True); held(f'the move is made, members\' sign-in {offered}',r[0] in(200,204),str(r)); held('and nobody else got in at any step',not Between.found,str(Between.found))
    m=S(b,'GET','/settings/main')[1]; held('the sign-in of members is as it was',m['mediaServerLogin'] is offered and m['mediaServerType']==3,str((m['mediaServerLogin'],m['mediaServerType']))); held('no note is left',not NOTE.exists()); Between.killed.terminate(); Between.killed.wait()
print('=== HOW LONG'); j,e,b,a,owner=ready(True); a.terminate(); a.wait(); r=through(b,e,e['op'],None,False); t=Between.marks
print('writes',[(p,round(z-t[0][1],3)) for p,s,z in t]); print('WINDOW number 4 to signed in: %.0f ms, members shut out: %.0f ms'%((t[1][2]-t[0][2])*1000,(t[-1][2]-t[0][2])*1000)); Between.killed.terminate(); Between.killed.wait()
print('=== KILLED after each write, a stranger asking, then the adapter started again')
for cut in range(1,len(t)+1):
    j,e,b,a,owner=ready(True); a.terminate(); a.wait(); through(b,e,e['op'],cut,False); Between.killed.wait(); held(f'killed after write {cut}: the note is there',NOTE.exists()); mode=oct(NOTE.stat().st_mode&0o777) if NOTE.exists() else '-'; held('and only its owner reads it',mode=='0o600',mode)
    held('and a stranger gets in nowhere',not stranger(b,e['op'],f'killed after {cut}'))
    a=adapter(b); time.sleep(3); s=S(b,'GET','/settings/jellyfin')[1]['ip'],S(b,'GET','/settings/main')[1]; held('started again it is put right unasked',s[0]==e['host'] and s[1]['mediaServerType']!=4 and s[1]['mediaServerLogin'] is True and not NOTE.exists(),str((s[0],s[1]['mediaServerType'],s[1].get('mediaServerLogin'),NOTE.exists())))
    r=ask('establish',source=owned(e)); u=S(b,'GET','/user/1')[1]; held('and the owner is moved',r[0] in(200,204) and u['jellyfinUserId']==e['op'],str(r)); a.terminate(); a.wait()
print('=== KILLED, and the note damaged as well')
for cut in (1,2):
    j,e,b,a,owner=ready(True); a.terminate(); a.wait(); through(b,e,e['op'],cut,False); Between.killed.wait(); NOTE.write_text('{"link":'); a=adapter(b); time.sleep(3)
    held(f'damaged after write {cut}: a stranger gets in nowhere',not stranger(b,e['op'],f'damaged after {cut}')); held('and it is left where it was',NOTE.exists())
    r=ask('establish',source=owned(e)); print('  moved again:',r)
    if S(b,'GET','/settings/jellyfin')[1]['ip']=='':
        held('reaching nothing, it is not opened',r[0]>=400); link(e); held('pointed, still nobody gets in',not stranger(b,e['op'],'pointed again')); r=ask('establish',source=owned(e))
    m=S(b,'GET','/settings/main')[1]; u=S(b,'GET','/user/1')[1]; held('the seed\'s own way puts it right',r[0] in(200,204) and u['jellyfinUserId']==e['op'] and m['mediaServerType']==3 and m['mediaServerLogin'] is True and not NOTE.exists(),str((r,m['mediaServerType'],m['mediaServerLogin'],NOTE.exists())))
    held('and nobody else is let in after',not stranger(b,e['op'],'after')); o=member(b,'ana',e['pw']); held('ana signs in again',call(b,'GET','/auth/me',opener=o)[0]==200); a.terminate(); a.wait()
print('=== A FRESH SEERR, before its owner signs in'); sh('docker','rm','-fv','msvc-seerr',ok=False); b=seerr(); print('  a stranger on a fresh one:',stranger(b,MINE,'fresh')); print('  who owns it now:',S(b,'GET','/user/1'))
print('BROKEN:',BAD); sys.exit(1 if BAD else 0)
