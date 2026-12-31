//! Offline, self-contained HTML viewer pages for the loopback file preview server (`M33-P96`).
//! Zero external network references, zero middle dots, safe DOM rendering via `textContent`.

/// Strict CSP for viewer wrapper pages served by `preview_srv`.
pub(crate) const VIEWER_CSP: &str =
    "default-src 'self' 'unsafe-inline' data: blob:; connect-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; frame-ancestors 'none'";

/// Strict CSP for raw `.html`, `.htm`, `.xhtml`, and `.svg` files served directly.
pub(crate) const RAW_HTML_CSP: &str =
    "default-src 'self' 'unsafe-inline' data: blob:; connect-src 'none'; frame-ancestors 'none'";

pub(crate) fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn page_shell(title: &str, raw_url: &str, controls: &str, extra_css: &str, body: &str, script: &str) -> String {
    let t = escape_html(title);
    let r = escape_html(raw_url);
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{t}</title>
<style>
:root{{color-scheme:dark;--bg:#111318;--bar:#1a1e26;--bd:#2c3340;--fg:#e6e9ef;--mut:#9aa4b5;--acc:#5b9dff}}
*{{box-sizing:border-box}}
html,body{{margin:0;height:100%;background:var(--bg);color:var(--fg);font:13px/1.4 ui-sans-serif,system-ui,sans-serif;overflow:hidden}}
header{{height:40px;display:flex;align-items:center;gap:8px;padding:0 12px;background:var(--bar);border-bottom:1px solid var(--bd)}}
header .name{{font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:45vw}}
header .info{{color:var(--mut);font-size:12px;margin-right:auto;white-space:nowrap}}
button,a.btn,input{{background:#242a35;color:var(--fg);border:1px solid var(--bd);border-radius:6px;padding:4px 9px;font:12px ui-sans-serif,system-ui,sans-serif;text-decoration:none}}
button,a.btn{{cursor:pointer}}
button:hover,a.btn:hover{{border-color:var(--acc)}}
button.on{{background:#243554;border-color:var(--acc)}}
input{{outline:none;min-width:160px}}
input:focus{{border-color:var(--acc)}}
main{{position:relative;height:calc(100% - 40px);width:100%;overflow:auto}}
.note{{padding:16px;color:var(--mut)}}
{extra_css}
</style>
</head>
<body>
<header>
<span class="name" title="{t}">{t}</span>
<span class="info" id="info"></span>
{controls}
<a class="btn" href="{r}" target="_blank" rel="noopener">Raw</a>
</header>
<main id="main">{body}</main>
<script>
const RAW_URL = "{r}";
const INFO = document.getElementById("info");
{script}
</script>
</body>
</html>
"#
    )
}

/// Interactive offline image viewer (SVG stays script-sandboxed inside `<img>`).
pub(crate) fn image_page(title: &str, raw_url: &str) -> String {
    let r = escape_html(raw_url);
    page_shell(
        title,
        raw_url,
        r#"<button id="fit">Fit</button><button id="one">1:1</button><button id="chk">Checker</button>"#,
        r#"main{overflow:hidden;display:flex;align-items:center;justify-content:center;cursor:grab;user-select:none}
main.drag{cursor:grabbing}
main.chk{background:repeating-conic-gradient(#1f242e 0% 25%,#2a303d 0% 50%) 0 0/20px 20px}
img#img{max-width:none;max-height:none;transform-origin:center center;image-rendering:auto;pointer-events:none}"#,
        &format!(r#"<img id="img" src="{r}" alt="">"#),
        r#"const img = document.getElementById("img"), main = document.getElementById("main");
let s = 1, tx = 0, ty = 0, drag = null, fitScale = 1;
const apply = () => { img.style.transform = `translate(${tx}px,${ty}px) scale(${s})`; INFO.textContent = img.naturalWidth ? `${img.naturalWidth} x ${img.naturalHeight} / ${Math.round(s * 100)}%` : "loading"; };
const doFit = () => { if (!img.naturalWidth) return; fitScale = Math.min(1, (main.clientWidth - 24) / img.naturalWidth, (main.clientHeight - 24) / img.naturalHeight); s = fitScale > 0 ? fitScale : 1; tx = 0; ty = 0; apply(); };
img.onload = doFit;
img.onerror = () => { INFO.textContent = "failed to load image"; };
window.addEventListener("resize", () => { if (Math.abs(s - fitScale) < 1e-3) doFit(); });
document.getElementById("fit").onclick = doFit;
document.getElementById("one").onclick = () => { s = 1; tx = 0; ty = 0; apply(); };
const chkBtn = document.getElementById("chk");
chkBtn.onclick = () => { const on = main.classList.toggle("chk"); chkBtn.classList.toggle("on", on); };
main.addEventListener("wheel", e => { e.preventDefault(); const f = e.deltaY < 0 ? 1.15 : 1 / 1.15; s = Math.max(0.05, Math.min(32, s * f)); apply(); }, { passive: false });
main.addEventListener("pointerdown", e => { drag = [e.clientX, e.clientY, tx, ty]; main.classList.add("drag"); main.setPointerCapture(e.pointerId); });
main.addEventListener("pointermove", e => { if (!drag) return; tx = drag[2] + (e.clientX - drag[0]); ty = drag[3] + (e.clientY - drag[1]); apply(); });
main.addEventListener("pointerup", () => { drag = null; main.classList.remove("drag"); });"#,
    )
}

/// Offline RFC-4180 CSV/TSV sticky-header table viewer with search and column sort.
pub(crate) fn csv_page(title: &str, raw_url: &str, sep: char) -> String {
    let sep_lit = if sep == '\t' { "\\t" } else { "," };
    let script = format!(
        r#"const SEP = "{sep_lit}", CAP = 2000;
const tbl = document.getElementById("tbl"), q = document.getElementById("q");
let header = [], rows = [], sortCol = -1, sortAsc = true;
function parse(text) {{
  const out = []; let row = [], cell = "", quote = false;
  for (let i = 0; i < text.length; i++) {{
    const c = text[i];
    if (quote) {{
      if (c === '"' && text[i + 1] === '"') {{ cell += '"'; i++; }}
      else if (c === '"') quote = false;
      else cell += c;
    }} else if (c === '"') quote = true;
    else if (c === SEP) {{ row.push(cell); cell = ""; }}
    else if (c === "\n") {{ row.push(cell); out.push(row); row = []; cell = ""; }}
    else if (c !== "\r") cell += c;
  }}
  if (cell.length || row.length) {{ row.push(cell); out.push(row); }}
  return out;
}}
function render() {{
  const term = q.value.trim().toLowerCase();
  let view = term ? rows.filter(r => r.some(c => c.toLowerCase().includes(term))) : rows.slice();
  if (sortCol >= 0) {{
    view.sort((a, b) => {{
      const x = a[sortCol] || "", y = b[sortCol] || "";
      const nx = Number(x), ny = Number(y);
      const cmp = (x !== "" && y !== "" && !Number.isNaN(nx) && !Number.isNaN(ny)) ? nx - ny : x.localeCompare(y);
      return sortAsc ? cmp : -cmp;
    }});
  }}
  const shown = view.slice(0, CAP);
  tbl.textContent = "";
  const thead = document.createElement("thead"), hr = document.createElement("tr");
  header.forEach((h, idx) => {{
    const th = document.createElement("th");
    th.textContent = h + (sortCol === idx ? (sortAsc ? " ^" : " v") : "");
    th.onclick = () => {{ if (sortCol === idx) sortAsc = !sortAsc; else {{ sortCol = idx; sortAsc = true; }} render(); }};
    hr.appendChild(th);
  }});
  thead.appendChild(hr); tbl.appendChild(thead);
  const tbody = document.createElement("tbody");
  for (const r of shown) {{
    const tr = document.createElement("tr");
    for (let i = 0; i < header.length; i++) {{ const td = document.createElement("td"); td.textContent = r[i] ?? ""; tr.appendChild(td); }}
    tbody.appendChild(tr);
  }}
  tbl.appendChild(tbody);
  INFO.textContent = view.length > CAP ? `${{shown.length}} of ${{view.length}} rows (${{rows.length}} total, capped)` : `${{view.length}} rows / ${{header.length}} cols`;
}}
q.oninput = render;
fetch(RAW_URL).then(r => {{ if (!r.ok) throw new Error(r.status); return r.text(); }}).then(t => {{
  const all = parse(t);
  header = all[0] || []; rows = all.slice(1);
  render();
}}).catch(e => {{ INFO.textContent = "failed: " + e; }});"#
    );
    page_shell(
        title,
        raw_url,
        r#"<input id="q" type="search" placeholder="Filter rows...">"#,
        r#"table{border-collapse:collapse;width:100%;font:12px/1.35 ui-monospace,monospace}
th,td{border:1px solid var(--bd);padding:4px 8px;text-align:left;vertical-align:top;white-space:pre-wrap;word-break:break-word}
th{position:sticky;top:0;background:#1e232d;cursor:pointer;user-select:none;z-index:2}
tbody tr:nth-child(even){background:#151820}"#,
        r#"<table id="tbl"></table>"#,
        &script,
    )
}

/// Offline JSON / JSONL collapsible tree viewer with search filter.
pub(crate) fn json_page(title: &str, raw_url: &str) -> String {
    page_shell(
        title,
        raw_url,
        r#"<input id="q" type="search" placeholder="Filter keys or values..."><button id="exp">Expand</button><button id="col">Collapse</button>"#,
        r#"main{padding:10px 14px;font:12px/1.45 ui-monospace,monospace}
details{margin-left:14px}summary{cursor:pointer;color:#b8c7e0;list-style-position:outside}
.leaf{margin-left:14px;white-space:pre-wrap;word-break:break-word}.k{color:#7cc4ff}.s{color:#98e08e}.n{color:#f5b971}.b{color:#d99bff}.u{color:#9aa4b5}"#,
        r#"<div id="root"></div>"#,
        r#"const root = document.getElementById("root"), q = document.getElementById("q");
let data = null, isJsonl = false, nodes = 0; const MAX_NODES = 10000;
function span(cls, txt) { const el = document.createElement("span"); el.className = cls; el.textContent = txt; return el; }
function matches(v, term) {
  if (!term) return true;
  if (v === null || typeof v !== "object") return String(v).toLowerCase().includes(term);
  return Object.entries(v).some(([k, val]) => k.toLowerCase().includes(term) || matches(val, term));
}
function build(key, val, depth, term) {
  if (++nodes > MAX_NODES) return null;
  if (val === null || typeof val !== "object") {
    const row = document.createElement("div"); row.className = "leaf";
    if (key !== null) { row.appendChild(span("k", JSON.stringify(key) + ": ")); }
    const cls = val === null ? "u" : typeof val === "string" ? "s" : typeof val === "number" ? "n" : "b";
    row.appendChild(span(cls, JSON.stringify(val)));
    return row;
  }
  const arr = Array.isArray(val), entries = arr ? val.map((v, i) => [String(i), v]) : Object.entries(val);
  const det = document.createElement("details");
  if (depth < 2 || term) det.open = true;
  const sum = document.createElement("summary");
  sum.textContent = (key !== null ? JSON.stringify(key) + ": " : "") + (arr ? `[${entries.length}]` : `{${entries.length}}`);
  det.appendChild(sum);
  for (const [k, v] of entries) {
    if (term && !k.toLowerCase().includes(term) && !matches(v, term)) continue;
    const ch = build(arr ? Number(k) : k, v, depth + 1, term);
    if (!ch) { const n = document.createElement("div"); n.className = "note"; n.textContent = "truncated at 10000 nodes"; det.appendChild(n); break; }
    det.appendChild(ch);
  }
  return det;
}
function render() {
  root.textContent = ""; nodes = 0;
  const term = q.value.trim().toLowerCase();
  const el = build(null, data, 0, term);
  if (el) root.appendChild(el);
  INFO.textContent = `${isJsonl ? "JSONL" : "JSON"} / ${Math.min(nodes, MAX_NODES)}${nodes > MAX_NODES ? "+" : ""} nodes`;
}
q.oninput = render;
document.getElementById("exp").onclick = () => root.querySelectorAll("details").forEach(d => d.open = true);
document.getElementById("col").onclick = () => root.querySelectorAll("details").forEach(d => d.open = false);
fetch(RAW_URL).then(r => { if (!r.ok) throw new Error(r.status); return r.text(); }).then(t => {
  try { data = JSON.parse(t); }
  catch (_) {
    isJsonl = true;
    data = t.split(/\r?\n/).filter(l => l.trim().length > 0).map(l => { try { return JSON.parse(l); } catch (_) { return l; } });
  }
  render();
}).catch(e => { INFO.textContent = "failed: " + e; });"#,
    )
}

/// Offline pure-WebGL1 3D model viewer for binary/ASCII `.stl`, `.obj`, and `.glb`.
pub(crate) fn model3d_page(title: &str, raw_url: &str, ext: &str) -> String {
    let ext_esc = escape_html(ext);
    let script = format!(
        r#"const EXT = "{ext_esc}", cv = document.getElementById("cv"), msg = document.getElementById("msg");
const gl = cv.getContext("webgl") || cv.getContext("experimental-webgl");
if (!gl) {{ msg.textContent = "WebGL is unavailable in this viewer. Use Raw to open in an external 3D app."; msg.hidden = false; INFO.textContent = "no WebGL"; }}
else {{
  const vs = `attribute vec3 p; attribute vec3 n; uniform mat4 mvp; varying vec3 vn; void main(){{vn=n;gl_Position=mvp*vec4(p,1.0);}}`;
  const fs = `precision mediump float; varying vec3 vn; void main(){{vec3 n=normalize(vn);float d=abs(dot(n,normalize(vec3(0.4,0.8,0.6))));vec3 c=vec3(0.62,0.72,0.86)*(0.25+0.75*d);gl_FragColor=vec4(c,1.0);}}`;
  const sh = (t, src) => {{ const s = gl.createShader(t); gl.shaderSource(s, src); gl.compileShader(s); return s; }};
  const prog = gl.createProgram(); gl.attachShader(prog, sh(gl.VERTEX_SHADER, vs)); gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, fs)); gl.linkProgram(prog); gl.useProgram(prog);
  const ap = gl.getAttribLocation(prog, "p"), an = gl.getAttribLocation(prog, "n"), um = gl.getUniformLocation(prog, "mvp");
  let vbuf = gl.createBuffer(), nbuf = gl.createBuffer(), vertCount = 0, wire = false;
  let yaw = 0.6, pitch = 0.4, dist = 2.8, panX = 0, panY = 0, drag = null;
  function flatNormals(pos) {{
    const n = new Float32Array(pos.length);
    for (let i = 0; i + 8 < pos.length; i += 9) {{
      const ax = pos[i+3]-pos[i], ay = pos[i+4]-pos[i+1], az = pos[i+5]-pos[i+2];
      const bx = pos[i+6]-pos[i], by = pos[i+7]-pos[i+1], bz = pos[i+8]-pos[i+2];
      let nx = ay*bz-az*by, ny = az*bx-ax*bz, nz = ax*by-ay*bx;
      const l = Math.hypot(nx, ny, nz) || 1; nx/=l; ny/=l; nz/=l;
      for (let k = 0; k < 9; k += 3) {{ n[i+k]=nx; n[i+k+1]=ny; n[i+k+2]=nz; }}
    }}
    return n;
  }}
  function normalize(pos) {{
    let mn = [Infinity,Infinity,Infinity], mx = [-Infinity,-Infinity,-Infinity];
    for (let i = 0; i < pos.length; i += 3) for (let k = 0; k < 3; k++) {{ if (pos[i+k]<mn[k]) mn[k]=pos[i+k]; if (pos[i+k]>mx[k]) mx[k]=pos[i+k]; }}
    const cx=(mn[0]+mx[0])/2, cy=(mn[1]+mx[1])/2, cz=(mn[2]+mx[2])/2;
    const sc = 2 / Math.max(mx[0]-mn[0], mx[1]-mn[1], mx[2]-mn[2], 1e-6);
    for (let i = 0; i < pos.length; i += 3) {{ pos[i]=(pos[i]-cx)*sc; pos[i+1]=(pos[i+1]-cy)*sc; pos[i+2]=(pos[i+2]-cz)*sc; }}
    return pos;
  }}
  function parseStl(buf) {{
    const dv = new DataView(buf);
    if (buf.byteLength >= 84 && 84 + dv.getUint32(80, true) * 50 === buf.byteLength) {{
      const n = dv.getUint32(80, true), out = new Float32Array(n * 9);
      for (let i = 0, o = 84; i < n; i++, o += 50) for (let k = 0; k < 9; k++) out[i*9+k] = dv.getFloat32(o + 12 + k*4, true);
      return out;
    }}
    const txt = new TextDecoder().decode(buf), arr = [], re = /vertex\s+([+-]?\d*\.?\d+(?:[eE][+-]?\d+)?)\s+([+-]?\d*\.?\d+(?:[eE][+-]?\d+)?)\s+([+-]?\d*\.?\d+(?:[eE][+-]?\d+)?)/g;
    let m; while ((m = re.exec(txt))) arr.push(+m[1], +m[2], +m[3]);
    return new Float32Array(arr);
  }}
  function parseObj(buf) {{
    const txt = new TextDecoder().decode(buf), vs = [], out = [];
    for (const line of txt.split(/\r?\n/)) {{
      const t = line.trim().split(/\s+/);
      if (t[0] === "v" && t.length >= 4) vs.push(+t[1], +t[2], +t[3]);
      else if (t[0] === "f" && t.length >= 4) {{
        const idx = t.slice(1).map(s => {{ let i = parseInt(s.split("/")[0], 10); return i < 0 ? vs.length / 3 + i : i - 1; }});
        for (let k = 1; k + 1 < idx.length; k++) for (const vi of [idx[0], idx[k], idx[k+1]]) out.push(vs[vi*3]||0, vs[vi*3+1]||0, vs[vi*3+2]||0);
      }}
    }}
    return new Float32Array(out);
  }}
  function parseGlb(buf) {{
    const dv = new DataView(buf);
    if (buf.byteLength < 20 || dv.getUint32(0, true) !== 0x46546c67) throw new Error("not a valid GLB");
    let off = 12, json = null, bin = null;
    while (off + 8 <= buf.byteLength) {{
      const len = dv.getUint32(off, true), typ = dv.getUint32(off + 4, true); off += 8;
      if (typ === 0x4e4f534a) json = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, off, len)));
      else if (typ === 0x004e4942) bin = new Uint8Array(buf, off, len);
      off += len;
    }}
    if (!json || !bin) throw new Error("missing GLB chunks");
    const accRead = i => {{
      const a = json.accessors[i], bv = json.bufferViews[a.bufferView], base = (bv.byteOffset||0) + (a.byteOffset||0), stride = bv.byteStride || 0;
      const comps = a.type === "VEC3" ? 3 : a.type === "VEC2" ? 2 : 1;
      const bd = new DataView(bin.buffer, bin.byteOffset, bin.byteLength);
      const out = new Float32Array(a.count * comps);
      const cs = a.componentType === 5126 ? 4 : a.componentType === 5125 ? 4 : a.componentType === 5123 || a.componentType === 5122 ? 2 : 1;
      const step = stride || comps * cs;
      for (let e = 0; e < a.count; e++) for (let c = 0; c < comps; c++) {{
        const p = base + e * step + c * cs;
        out[e*comps+c] = a.componentType===5126 ? bd.getFloat32(p,true) : a.componentType===5125 ? bd.getUint32(p,true) : a.componentType===5123 ? bd.getUint16(p,true) : a.componentType===5122 ? bd.getInt16(p,true) : a.componentType===5121 ? bd.getUint8(p) : bd.getInt8(p);
      }}
      return out;
    }};
    const out = [];
    for (const mesh of (json.meshes || [])) for (const pr of (mesh.primitives || [])) {{
      if (pr.attributes?.POSITION == null) continue;
      const pos = accRead(pr.attributes.POSITION);
      if (pr.indices != null) {{ const idx = accRead(pr.indices); for (let i = 0; i < idx.length; i++) {{ const v = idx[i]|0; out.push(pos[v*3], pos[v*3+1], pos[v*3+2]); }} }}
      else for (let i = 0; i < pos.length; i++) out.push(pos[i]);
    }}
    return new Float32Array(out);
  }}
  function mul(a, b) {{ const r = new Float32Array(16); for (let i=0;i<4;i++) for (let j=0;j<4;j++) r[i*4+j]=a[j]*b[i*4]+a[4+j]*b[i*4+1]+a[8+j]*b[i*4+2]+a[12+j]*b[i*4+3]; return r; }}
  function draw() {{
    const w = cv.width = cv.clientWidth * devicePixelRatio, h = cv.height = cv.clientHeight * devicePixelRatio;
    gl.viewport(0, 0, w, h); gl.clearColor(0.07, 0.08, 0.1, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST);
    if (!vertCount) return;
    const f = 1 / Math.tan(Math.PI / 8), asp = w / Math.max(h, 1), n = 0.05, fa = 50;
    const proj = new Float32Array([f/asp,0,0,0, 0,f,0,0, 0,0,(fa+n)/(n-fa),-1, 0,0,(2*fa*n)/(n-fa),0]);
    const cy=Math.cos(yaw), sy=Math.sin(yaw), cp=Math.cos(pitch), sp=Math.sin(pitch);
    const ry = new Float32Array([cy,0,-sy,0, 0,1,0,0, sy,0,cy,0, 0,0,0,1]);
    const rx = new Float32Array([1,0,0,0, 0,cp,sp,0, 0,-sp,cp,0, 0,0,0,1]);
    const tr = new Float32Array([1,0,0,0, 0,1,0,0, 0,0,1,0, panX,panY,-dist,1]);
    gl.uniformMatrix4fv(um, false, mul(proj, mul(tr, mul(rx, ry))));
    gl.bindBuffer(gl.ARRAY_BUFFER, vbuf); gl.vertexAttribPointer(ap, 3, gl.FLOAT, false, 0, 0); gl.enableVertexAttribArray(ap);
    gl.bindBuffer(gl.ARRAY_BUFFER, nbuf); gl.vertexAttribPointer(an, 3, gl.FLOAT, false, 0, 0); gl.enableVertexAttribArray(an);
    gl.drawArrays(wire ? gl.LINES : gl.TRIANGLES, 0, vertCount);
  }}
  window.addEventListener("resize", draw);
  document.getElementById("wire").onclick = e => {{ wire = !wire; e.target.classList.toggle("on", wire); draw(); }};
  document.getElementById("rst").onclick = () => {{ yaw = 0.6; pitch = 0.4; dist = 2.8; panX = 0; panY = 0; draw(); }};
  cv.addEventListener("wheel", e => {{ e.preventDefault(); dist = Math.max(0.4, Math.min(20, dist * (e.deltaY < 0 ? 0.9 : 1.1))); draw(); }}, {{ passive: false }});
  cv.addEventListener("pointerdown", e => {{ drag = [e.clientX, e.clientY, yaw, pitch, panX, panY, e.shiftKey]; cv.setPointerCapture(e.pointerId); }});
  cv.addEventListener("pointermove", e => {{
    if (!drag) return; const dx = e.clientX - drag[0], dy = e.clientY - drag[1];
    if (drag[6]) {{ panX = drag[4] + dx * 0.005; panY = drag[5] - dy * 0.005; }}
    else {{ yaw = drag[2] + dx * 0.01; pitch = Math.max(-1.5, Math.min(1.5, drag[3] + dy * 0.01)); }}
    draw();
  }});
  cv.addEventListener("pointerup", () => drag = null);
  fetch(RAW_URL).then(r => {{ if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); }}).then(buf => {{
    let pos = EXT === "stl" ? parseStl(buf) : EXT === "obj" ? parseObj(buf) : EXT === "glb" ? parseGlb(buf) : null;
    if (!pos || !pos.length) throw new Error("unsupported or empty 3D mesh (supports .stl, .obj, .glb)");
    pos = normalize(pos); const nrm = flatNormals(pos); vertCount = Math.floor(pos.length / 3);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbuf); gl.bufferData(gl.ARRAY_BUFFER, pos, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, nbuf); gl.bufferData(gl.ARRAY_BUFFER, nrm, gl.STATIC_DRAW);
    INFO.textContent = `${{vertCount}} verts / ${{Math.floor(vertCount / 3)}} tris`;
    draw();
  }}).catch(e => {{ msg.textContent = "Cannot preview 3D file: " + e.message; msg.hidden = false; INFO.textContent = "error"; }});
}}"#
    );
    page_shell(
        title,
        raw_url,
        r#"<button id="wire">Wireframe</button><button id="rst">Reset</button>"#,
        r#"main{overflow:hidden}canvas{display:block;width:100%;height:100%}#msg{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;padding:24px;color:var(--mut);text-align:center}"#,
        r#"<canvas id="cv"></canvas><div id="msg" hidden></div>"#,
        &script,
    )
}

/// Dark centered audio/video wrapper pointing to the range-capable raw URL.
pub(crate) fn media_page(title: &str, raw_url: &str, is_video: bool) -> String {
    let r = escape_html(raw_url);
    let body = if is_video {
        format!(r#"<video id="m" controls autoplay preload="metadata" src="{r}"></video>"#)
    } else {
        format!(r#"<audio id="m" controls autoplay preload="metadata" src="{r}"></audio>"#)
    };
    page_shell(
        title,
        raw_url,
        "",
        r#"main{display:flex;align-items:center;justify-content:center;padding:16px}
video{max-width:100%;max-height:100%;background:#000;border-radius:8px}audio{width:min(560px,90vw)}"#,
        &body,
        r#"const m = document.getElementById("m");
m.onloadedmetadata = () => { INFO.textContent = isFinite(m.duration) ? `${Math.round(m.duration)}s` : ""; };
m.onerror = () => { INFO.textContent = "unsupported media format"; };"#,
    )
}

/// Opens a regular file read-only without following symlinks (`O_NOFOLLOW | O_NONBLOCK`).
pub(crate) fn open_readonly_nofollow(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use lico_os::unix::fs::OpenOptionsExt;
    use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
    std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path)
}
