//! The far end of the word search on another computer (`ssh_kept_find`): the script that is sent there each time.
//!
//! On its command line are the kind of the kept records and numbers; on its standard input one JSON object: `words` (folded), `limit`, `after` (the key of the
//! record the page starts after, or none), `from` (the byte the page goes on from inside that record, or none) and `accounts` (pairs of the name of an account
//! and its program, `claude` or `codex`).
//!
//! It makes one list of three kinds of record, the newest first:
//! - `KIND:NAME`: the records Lico keeps there (`<state>/lico/kept/KIND/NAME.jsonl`), regular files of that user closed to everybody else, in a folder that is;
//! - `claude:ID@ACCOUNT`: the conversations Claude Code wrote under an account named (`accounts/ACCOUNT/claude/projects/*/ID.jsonl`);
//! - `codex:ID@ACCOUNT`: those Codex wrote (`accounts/ACCOUNT/codex/sessions/**/*.jsonl`, the id as the name of the file gives it).
//!
//! A record of a program is a regular file of that user with the mode that program gave it; no link is followed, for a folder or for a file, and a helper's
//! record (`agent-...`) is no conversation. A text of a `user` or `assistant` line is a saying; of what the person's side holds that a program wrote for itself
//! the caller is the judge (it gets the beginning of such a text with the part that holds the words).
//!
//! It answers with lines that begin with `LICO_KEPT `: one JSON object for each record that holds the words, then
//! `end LOOKED MATCHED CUT LAST MORE CAPPED`, or `err CODE`. `LAST` is where the page that follows starts: a key, or `KEY+BYTE` when the time ended inside a
//! record in whose part read so far nothing held the words.

pub(crate) const FAR: &str = r#"
import json, os, re, stat, sys, time
kind = sys.argv[1]
note_top, first_top, said_top, keep, budget, line_top, names_top, start_top = [int(a) for a in sys.argv[2:6] + sys.argv[7:11]]
end_at = time.monotonic() + float(sys.argv[6])
def say(text):
    print('LICO_KEPT ' + text)
plain = re.compile(r'[a-z0-9_][a-z0-9_-]{0,63}\Z')
ident = re.compile(r'[A-Za-z0-9_][A-Za-z0-9_-]{0,63}\Z')
named = re.compile(r'[A-Za-z0-9_-]{1,64}\Z')
try:
    ask = json.loads(sys.stdin.buffer.read(65536).decode('utf-8'))
    words, after, begin, limit, accounts = ask['words'], ask.get('after'), int(ask.get('from') or 0), int(ask['limit']), ask.get('accounts') or []
    if not (isinstance(words, list) and words and all(isinstance(w, str) and w for w in words)) or not (after is None or isinstance(after, str)) or begin < 0 or (begin and after is None):
        raise ValueError
    if not (isinstance(accounts, list) and all(isinstance(a, list) and len(a) == 2 and isinstance(a[0], str) and named.match(a[0]) and a[1] in ('claude', 'codex') for a in accounts)):
        raise ValueError
except Exception:
    say('err bad_request')
    sys.exit(0)
def fold(text):
    low = text.lower()
    if len(low) == len(text) and '\u03a3' not in text:
        return low
    return ''.join((c.lower()[:1] or c) for c in text)
def holds(text):
    low = fold(text)
    for w in words:
        if w not in low:
            return False
    return True
def part(text):
    low = fold(text)
    at = min([p for p in [low.find(w) for w in words] if p >= 0] or [0])
    first = max(0, at - said_top // 3)
    return [text[first:first + said_top], first > 0, len(text) <= said_top, text[:start_top] if first > 0 else '']
me = os.geteuid()
def mine(path, want):
    try:
        st = os.lstat(path)
    except OSError:
        return None
    return st if want(st.st_mode) and st.st_uid == me else None
left, capped = names_top, 0
def listed(path):
    global left, capped
    try:
        names = os.listdir(path)
    except OSError:
        return []
    if len(names) > left:
        names, capped = names[:left], 1
    left -= len(names)
    return names
home = os.path.expanduser('~')
base = os.environ.get('XDG_STATE_HOME') or os.path.join(home, '.local', 'state')
folder = os.path.join(base, 'lico', 'kept', kind)
found = []
try:
    seen = os.lstat(folder)
except OSError:
    seen = None
if seen is not None:
    if not stat.S_ISDIR(seen.st_mode) or seen.st_uid != me or seen.st_mode & 0o077:
        say('err record_refused')
        sys.exit(0)
    try:
        names = os.listdir(folder)
    except OSError:
        say('err remote_failed')
        sys.exit(0)
    for fn in names:
        if not fn.endswith('.jsonl') or not plain.match(fn[:-6]):
            continue
        st = mine(os.path.join(folder, fn), stat.S_ISREG)
        if st is not None and not st.st_mode & 0o077:
            found.append((int(st.st_mtime), kind + ':' + fn[:-6], st.st_size, os.path.join(folder, fn), None, None, fn[:-6]))
def theirs(path, prov, aid, sid):
    st = mine(path, stat.S_ISREG) if ident.match(sid) else None
    if st is not None:
        found.append((int(st.st_mtime), '%s:%s@%s' % (prov, sid, aid), st.st_size, path, prov, aid, sid))
root = os.path.join(os.path.realpath(os.path.join(home, '.local', 'state', 'lico')), 'accounts')
for aid, prov in accounts:
    top = os.path.join(root, aid, prov)
    if mine(os.path.join(root, aid), stat.S_ISDIR) is None or mine(top, stat.S_ISDIR) is None:
        continue
    if prov == 'claude':
        projects = os.path.join(top, 'projects')
        if mine(projects, stat.S_ISDIR) is None:
            continue
        for d in listed(projects):
            if mine(os.path.join(projects, d), stat.S_ISDIR) is None:
                continue
            for fn in listed(os.path.join(projects, d)):
                if fn.endswith('.jsonl') and not fn.startswith('agent-'):
                    theirs(os.path.join(projects, d, fn), prov, aid, fn[:-6])
    else:
        stack = [(os.path.join(top, 'sessions'), 0)]
        while stack:
            cur, depth = stack.pop()
            if depth > 5 or mine(cur, stat.S_ISDIR) is None:
                continue
            for fn in listed(cur):
                if not fn.endswith('.jsonl'):
                    stack.append((os.path.join(cur, fn), depth + 1))
                    continue
                stem = fn[:-6]
                theirs(os.path.join(cur, fn), prov, aid, stem[-36:] if fn.startswith('rollout-') and len(stem) > 36 else stem)
found.sort(reverse=True)
once, keys = [], set()
for f in found:
    if f[1] not in keys:
        keys.add(f[1])
        once.append(f)
found = once
start = 0
if after is not None:
    at = [i for i, f in enumerate(found) if f[1] == after]
    if not at:
        say('err record_not_found')
        sys.exit(0)
    start = at[0] + (0 if begin else 1)
def opened(path, closed):
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    except OSError:
        return None
    try:
        st = os.fstat(fd)
        if stat.S_ISREG(st.st_mode) and st.st_uid == me and not (closed and st.st_mode & 0o077):
            return fd, st
    except OSError:
        pass
    os.close(fd)
    return None
def texts(content, kinds):
    if isinstance(content, str):
        return [content]
    if isinstance(content, list):
        return [b['text'] for b in content if isinstance(b, dict) and b.get('type') in kinds and isinstance(b.get('text'), str)]
    return []
def sayings(prov, v):
    if prov is None:
        if v.get('t') in ('user', 'assistant') and isinstance(v.get('text'), str):
            return v['t'] == 'user', [v['text']]
    elif prov == 'claude':
        if v.get('type') in ('user', 'assistant') and v.get('isSidechain') is not True and v.get('isMeta') is not True and isinstance(v.get('message'), dict):
            return v['type'] == 'user', texts(v['message'].get('content'), ('text',))
    elif v.get('type') == 'response_item' and isinstance(v.get('payload'), dict):
        p = v['payload']
        if p.get('type') == 'message' and p.get('role') in ('user', 'assistant'):
            return p['role'] == 'user', texts(p.get('content'), ('input_text', 'output_text', 'text'))
    return None
own = ('<environment_context>', '<permissions instructions>', '<user_instructions>', '<INSTRUCTIONS>', '# AGENTS.md instructions')
def first_words(prov, said):
    if prov == 'codex':
        said = [t for t in said if not t.lstrip().startswith(own)]
    return '\n'.join(t for t in said if t.strip()).strip()[:first_top]
def parsed(ln):
    try:
        v = json.loads(ln.decode('utf-8'))
    except Exception:
        return None
    return v if isinstance(v, dict) else None
def head_of(fd, prov):
    where, given, first = None, None, ''
    try:
        raw = os.pread(fd, 65536, 0)
    except OSError:
        return where, given, first
    for ln in raw.split(b'\n')[:50]:
        v = parsed(ln)
        if v is None:
            continue
        if prov == 'claude' and where is None and isinstance(v.get('cwd'), str):
            where = v['cwd']
        if prov == 'codex' and v.get('type') == 'session_meta' and isinstance(v.get('payload'), dict):
            p = v['payload']
            if isinstance(p.get('id'), str) and ident.match(p['id']):
                given = p['id']
            if isinstance(p.get('cwd'), str):
                where = p['cwd']
        got = sayings(prov, v)
        if got and got[0] and not first:
            first = first_words(prov, got[1])
    return where, given, first
spent = 0
def read(fd, prov, here, first):
    global spent
    said, late, tick, pos = [], False, 0, here
    with os.fdopen(fd, 'rb') as f:
        if here:
            f.seek(here)
        while True:
            tick += 1
            if tick % 64 == 0 and time.monotonic() >= end_at:
                late = True
                break
            ln = f.readline(line_top + 1)
            spent += len(ln)
            pos += len(ln)
            if not ln.endswith(b'\n'):
                if len(ln) <= line_top:
                    break
                while True:
                    more = f.readline(line_top)
                    spent += len(more)
                    pos += len(more)
                    if not more or more.endswith(b'\n'):
                        break
                continue
            v = parsed(ln)
            got = sayings(prov, v) if v is not None else None
            if not got:
                continue
            if not here and not first and got[0]:
                first = first_words(prov, got[1])
            for text in got[1]:
                if holds(text):
                    said.append((got[0], text))
                    del said[:-keep]
    return first, said, late, pos
looked, matched, cut, i, any_read = 0, 0, '-', start, False
last = '-' if after is None else (after + '+%d' % begin if begin else after)
while i < len(found):
    at, key, size, path, prov, aid, sid = found[i]
    here = begin if i == start else 0
    if time.monotonic() >= end_at:
        cut = 'time'
        break
    if any_read and spent + max(0, size - here) > budget:
        cut = 'budget'
        break
    got, any_read = opened(path, prov is None), True
    if got is None:
        looked, last, i = looked + 1, key, i + 1
        continue
    about = None
    if prov is None:
        side = opened(path[:-6] + '.about', True)
        if side is not None:
            try:
                raw = os.read(side[0], note_top + 1)
                about = json.loads(raw.decode('utf-8')) if len(raw) <= note_top else None
            except Exception:
                about = None
            os.close(side[0])
            if not isinstance(about, dict):
                about = None
    where, given, first = head_of(got[0], prov)
    first, said, late, pos = read(got[0], prov, here, first)
    if prov is None:
        title = about.get('title') if about else None
        where = about.get('cwd') if about else None
        head = (title if isinstance(title, str) and title.strip() else first) + '\n' + (where if isinstance(where, str) else '')
    else:
        head = first + '\n' + (where or '')
    by_head = not here and holds(head)
    if late and not (by_head or said):
        cut, last = 'time', '%s+%d' % (key, pos)
        break
    looked, last, i = looked + 1, key, i + 1
    if by_head or said:
        matched += 1
        if matched <= limit:
            hit = {'key': key, 'bytes': got[1].st_size, 'at': int(got[1].st_mtime), 'first': first, 'head': by_head, 'said': [[u] + part(t) for u, t in reversed(said)]}
            if prov is None:
                hit.update({'name': sid, 'about': about})
            else:
                hit.update({'prov': prov, 'account': aid, 'session': given or sid, 'cwd': where})
            say(json.dumps(hit))
    if late:
        cut = 'time'
        break
say('end %d %d %s %s %d %d' % (looked, matched, cut, last, i < len(found), capped))
"#;
