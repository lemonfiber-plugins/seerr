"""Everybody signed out of a real Seerr as the core does it: stopped, the adapter asked, started."""
import copy, os, pathlib, stat, sys, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lab import *
import lab
BAD = []; SHARED = pathlib.Path('/seerr'); SETTINGS = SHARED / 'settings.json'
CONF = pathlib.Path('/tmp/adapter'); AK = 'probe-adapter-key'; AT = 'http://127.0.0.1:18080'
ME = f'{os.getuid()}:{os.getgid()}'
def held(what, ok, why=''):
    print('HELD  ' if ok else 'BROKEN', what, '' if ok else str(why)[:600], flush=True)
    if not ok: BAD.append(what)
def adapter(base):
    CONF.mkdir(exist_ok=True); (CONF/'lemonfiber.key').write_text(AK); (CONF/'upstream.json').write_text(json.dumps({'api_key': KEY}))
    p = subprocess.Popen(['target/release/seerr-adapter', '--listen', '127.0.0.1:18080', '--upstream', base, '--configuration', str(CONF)], stderr=open('/tmp/adapter.log', 'a'))
    for _ in range(60):
        if call(AT, 'GET', '/lemonfiber/adapter/v1/about', Authorization=f'Bearer {AK}')[0] == 200: break
        time.sleep(.5)
    return p
def ask(op, **body): return call(AT, 'POST', f'/lemonfiber/request.intake/v1/{op}', body, Authorization=f'Bearer {AK}')
def source(m, **cred): return dict(at=f'http://{m["host"]}:8096', protocol=m['kind'], credential=cred, members_sign_in=True)
def modes(when):
    seen = {}
    for one in (SHARED, SETTINGS):
        s = os.lstat(one); seen[one.name] = (f'{s.st_uid}:{s.st_gid}', oct(stat.S_IMODE(s.st_mode)))
    print('   modes', when, seen, flush=True); return seen
PORT = 15055
def seerr_up():
    sh('docker', 'run', '-d', '--pull', 'never', '--name', 'msvc-seerr', '--network', NET, '--user', ME, '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges', '--memory', '1500m',
       '-e', f'API_KEY={KEY}', '-e', 'LOG_LEVEL=info', '-v', f'{SHARED}:/app/config', '-p', f'127.0.0.1:{PORT}:5055', lab.SEERR)
    b = f'http://127.0.0.1:{PORT}'; wait(b, '/api/v1/status'); return b + '/api/v1'
def stop(): sh('docker', 'stop', '-t', '20', 'msvc-seerr')
def start(b): sh('docker', 'start', 'msvc-seerr'); wait(b.removesuffix('/api/v1'), '/api/v1/status')
def every(b):
    main = S(b, 'GET', '/settings/main')[1]
    users = {u['id']: {k: v for k, v in u.items() if k not in ('updatedAt',)} for u in S(b, 'GET', '/user?take=50')[1]['results']}
    return dict(main=main, jellyfin=S(b, 'GET', '/settings/jellyfin')[1], public=S(b, 'GET', '/settings/public')[1], users=users,
                own={i: S(b, 'GET', f'/user/{i}/settings/main')[1] for i in users})
def requested(b): return {r['id']: (r['media']['tmdbId'], r['requestedBy']['id'], r['status'], r['type']) for r in S(b, 'GET', '/request?take=1000')[1]['results']}
def me(b, o): return call(b, 'GET', '/auth/me', opener=o)
def differs(before, after):
    one, two = json.loads(before), json.loads(after); a, z = copy.deepcopy(one), copy.deepcopy(two)
    a.pop('sessionSecret', None); z.pop('sessionSecret', None); return [k for k in {*a, *z} if a.get(k) != z.get(k)], one.get('sessionSecret'), two.get('sessionSecret')
def round_of(kind):
    print(f'=== a Seerr that was on {kind} from the start', flush=True)
    gone(); subprocess.run(['sudo', 'rm', '-rf', str(SHARED)], check=True); subprocess.run(['sudo', 'install', '-d', '-o', str(os.getuid()), '-g', str(os.getgid()), '-m', '755', str(SHARED)], check=True)
    SETTINGS.write_bytes(pathlib.Path('config/seerr/settings.json').read_bytes()); SETTINGS.chmod(0o644)
    sh('docker', 'network', 'create', NET); m = media(kind); pw = m['pw']
    b = seerr_up(); modes('a fresh Seerr has started'); a = adapter(b.removesuffix('/api/v1'))
    r = ask('establish', source=source(m, **{'user-pass': dict(username='operator', password=PW)})); held('the owner signs in', r[0] in (200, 204), r)
    r = ask('configure_identity', source=source(m, **{'api-key': m['key']})); held('setup is finished', r[0] in (200, 204), r)
    held('ana is linked', ask('link_members', members=[m['ana']])[0] in (200, 204)); ana = ask('member_for', media_server_id=m['ana'])[1]
    seen = modes('settings have been saved'); held('its owner is the directory\'s, and only the owner writes it', seen['settings.json'][0] == seen['seerr'][0] == ME and int(seen['settings.json'][1], 8) & 0o022 == 0, seen)
    o = member(b, 'ana', pw); owner = member(b, 'operator', PW); held('ana and the owner are signed in', me(b, o)[0] == me(b, owner)[0] == 200)
    held('ana asks for a film', asks(b, o, 603)[0] == 201)
    may = ask('may_ask', id=ana); before = S(b, 'GET', f'/user/{ana}/settings/permissions')[1]; print('   may_ask', may, before)
    held('what she may ask for is read, and nothing is written', may[0] == 200 and may[1]['taken'] == 32 and S(b, 'GET', f'/user/{ana}/settings/permissions')[1] == before)
    took = ask('hold_requests', id=ana); held('and is what holding her back takes', took == may, took)
    held('nothing more from her, the owner or nobody', [ask('may_ask', id=i)[1]['taken'] for i in (ana, '1', '99')] == [0, 0, 0]); held('given back', ask('release_requests', id=ana, holding=took[1])[0] in (200, 204))
    was = SETTINGS.read_bytes(); r = ask('end_sessions'); held('while Seerr answers it is refused', r[0] >= 400 and 'still answers' in str(r[1]), r)
    held('and nothing changed', SETTINGS.read_bytes() == was and me(b, o)[0] == 200)
    by_hand = json.loads(was); by_hand['sessionSecret'] = ''; SETTINGS.write_text(json.dumps(by_hand, indent=1)); S(b, 'POST', '/settings/main', {'hideAvailable': False})
    print('   changed by hand while it runs, then a setting saved: the secret is', 'back' if json.loads(SETTINGS.read_text()).get('sessionSecret') else 'still empty')
    state, answered = every(b), []
    def asking():
        for film in [f for f in range(100, 2000) if f not in (603, 680)]:
            began = time.time(); s, t = call(b, 'POST', '/request', {'mediaType': 'movie', 'mediaId': film}, opener=o, timeout=30); answered.append((film, s, began, time.time()))
            if s == 0: return
    t = threading.Thread(target=asking); t.start(); time.sleep(1.5); told = time.time(); stop(); gone_at = time.time(); t.join(); took_in = [f for f, s, *_ in answered if s == 201]
    under_way = [f for f, s, x, y in answered if s == 201 and y > told]; print(f'   {len(took_in)} taken in; after the stop was told: {[(f, s) for f, s, x, y in answered if y > told]}; gone after {gone_at - told:.1f} s')
    held('requests went on until Seerr was gone', answered[-1][1] == 0 and len(took_in) > 3, answered[-3:])
    was, seen = SETTINGS.read_bytes(), modes('stopped'); (SHARED/'.settings.json.writing').write_text('left by a write cut off')
    r = ask('end_sessions'); held('stopped, every session is ended', r[0] in (200, 204), r); now = SETTINGS.read_bytes()
    secret = json.loads(was)['sessionSecret']; held('the secret alone is emptied, every other byte as it was', now == was.replace(json.dumps(secret).encode(), b'""', 1) and now != was, differs(was, now)[0])
    held('owner and mode as they were, and nothing beside it', modes('after the adapter') == seen and not (SHARED/'.settings.json.writing').exists())
    held('a second time says the same', ask('end_sessions')[0] in (200, 204) and SETTINGS.read_bytes() == now)
    held('Seerr stays stopped', sh('docker', 'inspect', '-f', '{{.State.Running}}', 'msvc-seerr') == 'false')
    began = time.time(); start(b); print(f'   Seerr answers again after {time.time() - began:.0f} s'); modes('started again')
    left, _, made = differs(was, SETTINGS.read_bytes()); held('it made itself another secret, and nothing else changed in its settings', made and made != secret and not left, left)
    held('OLD SESSIONS: both are refused', [me(b, o)[0], me(b, owner)[0]] == [403, 403], (me(b, o), me(b, owner))); held('and ask for nothing', asks(b, o, 5001)[0] == 403)
    n = member(b, 'ana', pw); held('ana signs in again, on the same account', str(me(b, n)[1].get('id')) == ana, me(b, n)); held('and her request arrives', asks(b, n, 680)[0] == 201)
    held('OLD SESSIONS: still refused after that', me(b, o)[0] == 403 and me(b, owner)[0] == 403)
    after = every(b); changed = [k for k in state if k not in ('users',) and state[k] != after[k]]
    people = lambda s: {i: {k: v for k, v in u.items() if k != 'requestCount'} for i, u in s['users'].items()}
    held('users, settings and the key are as they were', not changed and people(state) == people(after), (changed, [i for i in after['users'] if people(state).get(i) != people(after).get(i)]))
    kept = {f for f, *_ in requested(b).values()}; held('every request Seerr took in is there, those under way too', {603, 680, *took_in} <= kept, (took_in, kept)); held('and none was asked twice', len(requested(b)) == len(kept))
    held('the adapter goes on', ask('may_ask', id=ana)[1]['taken'] == 32); a.terminate(); a.wait()
    said = open('/tmp/adapter.log').read(); held('the adapter said no secret', secret not in said and KEY not in said)
for kind in ('emby', 'jellyfin'): round_of(kind)
print(open('/tmp/adapter.log').read()); print('BROKEN:', BAD); sys.exit(1 if BAD else 0)
