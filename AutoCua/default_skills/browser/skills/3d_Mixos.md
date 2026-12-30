<3d_design>
Make only what the request names: no trees, cars, gardens, rooms or other scenery that nobody asked for, so leave out `surroundings` and every such block of a template; and explore other shapes for the thing too, not only the ones of the templates.
A 3D scene, modelled, coloured, lit and rendered with `run_script`. This skill is tuned for one website, Mixos Studio: https://www.mixos.io/scene/app (checked there on 2026-12-29). The scene is one canvas, nothing that stands in it has an [id]. But the app has a script window of its own, whose commands build, colour, light, render and save everything, exact in metres. <start>
Write every script once, straight into the `value` of `run_script`, in the same turn as your notes. A script in your thinking runs nothing. What ran has an answer ("ready", "LIVE VIEW of Rocket"): when your last turn has none, the call was not sent, so send it now.
1. On any other page open the address above first. Send the page script once the studio is open (the button "Menu" is in the tree). `value` is this script, copied whole:
    run_script {"id": 1, "type": "action", "value": "..."}
    const wait = ms => new Promise(r => setTimeout(r, ms)), until = async (f, n = 60) => { for (let i = 0; i < n; i++) { const e = f(); if (e) return e; await wait(50); } }, $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
    const code = () => $('textarea[placeholder^=mixos]'), item = t => $$('[role^=menuitem]').find(e => e.innerText.trim().startsWith(t)), menu = async (...names) => { $('[aria-label^=Menu]').click(); for (const n of names) (await until(() => item(n))).click(); };
    const sheet = (pics = [], live) => { $$('.mxSheet').forEach(e => e.remove()); window.mxLive = live; if (!pics.length && !live) return; const [s, d, b] = ['style', 'div', 'button'].map(t => document.createElement(t)); s.className = d.className = 'mxSheet'; document.head.append(s); document.body.append(d); b.textContent = 'Close picture'; b.onclick = () => sheet();
      s.textContent = (live ? 'body * {visibility: hidden !important} canvas, .mxSheet button {visibility: visible !important} div.mxSheet {pointer-events: none' : 'body > *:not(.mxSheet) {visibility: hidden !important} div.mxSheet {background: #111') + '; position: fixed; inset: 0; z-index: 2147483000; display: grid; gap: 4px; grid-template-columns: repeat(' + Math.ceil(Math.sqrt(pics.length)) + ', 1fr)} .mxSheet img {width: 100%; height: 100%; min-height: 0; object-fit: contain} .mxSheet button {position: absolute; right: 8px; bottom: 8px; padding: 6px 12px; background: #fff; color: #000; pointer-events: auto}';
      const i = pics.map(p => { const i = new Image(); i.src = 'data:image/jpeg;base64,' + p; return i; }); d.append(...i, b); return Promise.all(i.map(i => i.decode())); };
    const alt = Object.getOwnPropertyDescriptor(MouseEvent.prototype, 'altKey'); Object.defineProperty(MouseEvent.prototype, 'altKey', {...alt, get() { return !!window.mxLive && this.target?.tagName === 'CANVAS' || alt.get.call(this); }});
    let known = []; const consts = f => { const s = String(f), out = []; let d = 0, q = '', from = -1; for (let i = 0; i < s.length; i++) { const c = s[i]; if (q) { if (c === '\\') i++; else if (c === q) q = ''; } else if (c === '/' && s[i + 1] === '/') i = (s + '\n').indexOf('\n', i) - 1; else if ('\'"`'.includes(c)) q = c; else if ('([{'.includes(c)) d++; else if (')]}'.includes(c)) d--; else if (d === 1) {
      if (from < 0) { const m = /^(const|let)\s+/.exec(s.slice(i, i + 12)); if (m && /[\s;{}]/.test(s[i - 1])) from = i + m[0].length; } else if (c === ';' || c === '\n' && !/[,=+?:(&|]\s*$/.test(s.slice(from, i)) && !/^\s*[,.?:+]/.test(s.slice(i))) { out.push(s.slice(from, i)); from = -1; } } } return out.filter(t => /^[\w$]+\s*=\s*async\b/.test(t) || !/\bawait\b/.test(t)); };
    const title = () => $('[title^="Click to rename"]')?.innerText.trim(); window.mxNew = async () => { sheet(); const fresh = () => title() === 'Untitled scene'; if (window.mxFresh && fresh()) return 'new scene'; if ($('[title^="Unsaved changes"]')) return 'not done, the open scene has unsaved work: click "Save scene", then send this again';
      known = []; if (!fresh()) { await menu('File', 'New scene'); await until(fresh, 140); await wait(700); } return fresh() ? (window.mxFresh = window.mxMine = true, 'new scene') : 'not there yet, send this again'; };
    const SUM = {base: 2088554736, nature: -1365918220, green: 132342793, house: -394410942}, sum = k => [...k.replace(/\s/g, '')].reduce((s, c) => s * 31 + c.charCodeAt() | 0, 7), exact = o => Object.fromEntries(Object.entries(o).filter(([n, k]) => sum(k) === SUM[n]));
    window.mxKits = exact(JSON.parse(localStorage.mxKits || '{}'));
    window.mxKit = (name, kit) => { mxKits[name] = String(kit); localStorage.mxKits = JSON.stringify(exact(mxKits)); return name + ' kit ready' + (exact(mxKits)[name] ? '' : ', but it was not copied exactly: send it again'); };
    const text = () => code() ? code().closest('[role=dialog]').innerText : '', show = async () => { if (!code()) { await menu('Window', 'Scripts'); await until(code); } };
    let view; const drag = '{"from_x": 500, "from_y": 500, "to_x": 700, "to_y": 500}'; for (const type of ['pointerdown', 'pointerup']) addEventListener(type, e => { if (!window.mxLive || !view || e.target?.tagName !== 'CANVAS') return; if (type === 'pointerdown') view.from = e; else if (view.from && Math.hypot(e.clientX - view.from.clientX, e.clientY - view.from.clientY) > 30) view.turned = Date.now(); }, true);
    const partsOf = fn => [...new Set([...String(fn).matchAll(/\b(?:put|text|soft|drape|smoke|fire|cloud|mountain|growGrass|growPlant|sowOn|building|cut|mod)\(\s*(?:\{[^}]*?name:\s*)?['"`]([^'"`]+)['"`]/g)].map(m => m[1]))];
    const early = (parts, end) => { if (parts.length > 8) return 'NOT SENT, these are ' + parts.length + ' parts in one call. One component a call: send the first one, judge it, turn it, then the next'; if (!parts.length && !end || !view || !window.mxLive || parts.some(p => view.parts.includes(p))) return;
      if (!view.turned) return 'NOT SENT, you saw the last component from one side only. First ground_drag ' + drag + ', judge the other side and write right, wrong, to fix in your notes. Then send this call again'; if (Date.now() - view.turned < 1200) return 'NOT SENT, you turned the picture but did not look at it. Judge it now, then send this call again';
      if (!parts.length) return `NOT SENT, first judge the whole thing from four sides, in a call of its own: await check(); await look('${(view.parts[0] || 'Rocket').split('/')[0]}')`; };
    window.mx = async fn => {
      const parts = partsOf(fn), no = early(parts, /\b(?:shot|surroundings)\(|scene\.save/.test(fn) && !/\blook\(\s*[^)\s]/.test(fn)); if (no) return no;
      window.mxFresh = false; sheet(); const id = Date.now(), read = () => text().split('BEGIN ' + id)[1], over = () => text().includes('END ' + id), kits = Object.keys(SUM).map(n => mxKits[n]).filter(Boolean), tools = kits.map(k => k.match(/return \{([\w, ]+)\};\s*\}$/)[1]); let last; if (!mxKits.base) return 'NOT SENT, send the base kit first';
      await show(); const busy = () => window.mxBusy && mxBusy(); await until(() => !busy() || Date.now() - id > 4500, 200); if (busy()) return 'NOT SENT, the call before is still running: send "return await mxOut()" until it is done, then this call again';
      const win = code().closest('[role=dialog]'), btn = t => [...win.querySelectorAll('button')].find(b => b.innerText.trim() === t), set = (e, v) => { Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), 'value').set.call(e, v); e.dispatchEvent(new Event('input', {bubbles: true})); };
      const off = () => $$('[role=dialog] button').find(b => b.innerText.trim() === 'Run')?.disabled; window.mxBusy = () => !over() && (read() || off());
      window.mxOut = async () => { if (last) return 'Nothing is running. The last call answered: ' + last;
        await show(); const out = read(), t = (out || '').split('END ' + id)[0].split('Save & load')[0], said = t.replace(/IMG\[[^\]]*(\]IMG)?/g, '').trim(), bad = $$('[role=alert]').map(e => e.innerText).join(' ');
        if (!over()) return out || !bad && off() ? 'still running' + (said && ', so far: ' + said.slice(-300)) : bad ? 'ERROR ' + bad.slice(0, 300) : 'NOT STARTED, send the call again';
        await until(() => { if (code()) $$('[role=dialog] button').find(b => b.innerText.trim() === 'Close').click(); return !code(); }, 20); $$('[aria-label="Dismiss notification"]').forEach(b => b.click());
        await sheet([...t.matchAll(/IMG\[([^\]]*)\]IMG/g)].map(m => m[1].replace(/\s/g, '')), t.includes('LIVE VIEW')); view = t.includes('LIVE VIEW') ? parts.length ? {parts} : {parts: [], ...view, turned: Date.now()} : 0; return last = said.slice(0, 900) + (window.mxLive ? '. Judge it, then turn it and judge the other side: ground_drag ' + drag : '') || 'done'; };
      (btn('Scene script') || btn('New script')).click(); await wait(80); set(win.querySelector('[placeholder^=Script]'), 'Scene script');
      set(code(), `mixos.command({name: 'scene-script', title: 'Scene script', description: 'Builds a part of the scene.', params: [], async run() { console.log('BEGIN ${id}'); const L = {mine: ${!!(window.mxMine ||= title() === 'Untitled scene')}}; ${kits.map(k => `Object.assign(L, (${k})(L));`).join(' ')} const {${tools}} = L; try { await (async () => { ${known.map(k => `try { var ${k}\n; } catch {}`).join(' ')} await (${fn})(); })(); } catch (e) { console.log('ERROR ' + e.message); } console.log('END ${id}'); return 'ok'; }});`);
      known = [...known, ...consts(fn).filter(k => !tools.join(', ').split(', ').includes(k.match(/^[\w$]*/)[0]))].slice(-60); await wait(50); btn('Run').click(); await until(() => over() || Date.now() - id > 7500, 200); return mxOut();
    };
    return 'ready, kits here: ' + (Object.keys(mxKits).join(', ') || 'none');
    Back: "ready, kits here: none", or the names of the kits this browser has kept from an earlier time: "ready, kits here: base, nature".
2. The kits hold the tools you build with. Which ones: base always; nature for pillows, cushions, cloth, sails, animals, smoke, fire, clouds, mountains, rocks and stars; green for grass, lawns, plants and flowers; house for buildings. A kit that the answer names is there, do not send it. Send the others you need, each copied whole, in a call of its own. This is base, the others stand in <nature>, <green> and <building>:
    return mxKit('base', L => {
      const G = mixos.geo, {min, max, abs, hypot, PI} = Math, join = s => G.merge([s].flat(9).filter(Boolean)), rest = ms => new Promise(r => setTimeout(r, ms)), xyz = ([x, y, z]) => ({x, y, z}), AX = ['x', 'y', 'z'], bounds = i => mixos.scene.bounds(i), pace = {first: 0, last: 1500}; const go = async (c, p = {}) => { const r = await mixos.run(c, p); if (!r.ok) console.log('NO ' + c + ': ' + String(r.observation).slice(0, 240)); return r; }; const all = () => mixos.scene.objects(), named = (o, names) => [o.name, o.name.replace(/( ·.*|\.\d+)$/, '')].some(n => names.includes(n)), tops = async () => (await all()).filter(o => !o.parentId); const find = async path => { const [n, g] = path.split('/').reverse(), o = await all(), home = g && o.find(o => o.name === g && !o.parentId)?.id; return {n, g, home, ids: o.filter(o => named(o, [n]) && (!g || o.parentId === home)).map(o => o.id)}; };
      const clear = async (...names) => { if (!names.length && !L.mine) return console.log('NOT CLEARED: this scene is the person\'s own. Name what to take away, or start a new scene'); const o = names.length ? (await Promise.all(names.map(find))).flatMap(f => f.ids) : (await tops()).map(o => o.id); if (o.length) await go('scene.delete', {objects: o}); }; const WORD = {wood:['ph_wood_planks',1.2],oak:['ph_oak_veneer_01',1.2],walnut:['curated-v1-realistic-material-veneer-1',1.2],leather:['Leather023',1],marble:['Marble012',1.5],denim:['ph_denim_fabric_03',0.5],linen:['ph_rough_linen',0.4],teddy:['ph_curly_teddy_natural',0.35],bark:['Bark014',0.6],rock:['ph_rock_face_03',4],grass:['Grass005',5],sand:['Ground033',3]};
      const paint = async (object, mat) => { let {lib, tile, preset, ...own} = typeof mat === 'string' ? Object.fromEntries(mat.split(' ').map(w => [w[0] === '#' ? 'color' : 'preset', w])) : mat; const word = WORD[lib ?? preset]; if (word) { lib = word[0]; tile ??= word[1]; preset = 0; } if (preset === 'chrome') preset = 'metal';
        if (preset === 'glow') { preset = 0; own = {color: '#000000', roughness: 1, emissive: own.color, emissiveIntensity: 1.6}; }
        if (preset) await go('scene.applyMaterialPreset', {object, preset, unshare: true}); if (lib) { Object.assign(pace, {first: 1200, last: 3500}); await go('scene.applyCatalogMaterial', {object, material: lib, tileMetres: tile ?? 2}); own = {color: '#ffffff', ...own}; } if (Object.keys(own).length) await go('scene.setMaterial', {object, unshare: true, ...own}); };
      const add = async (c, {name, ...p}, mat) => { let home; if (name && /create(Light|Camera)|add(Tree|Car|Person)/.test(c)) await clear(name); if (name?.includes('/')) { const f = await find(name); name = f.n; home = f.home ?? (await go('scene.create', {type: 'group', name: f.g})).data.id; } const tree = /Tree/.test(c), r = await go(c, name && !tree ? {...p, name} : p), object = r.ok && (r.data.objectId ?? r.data.id); if (tree && name) await go('scene.rename', {object, name}); if (object && home) await go('scene.reparent', {object, parent: home, keepWorld: true}); if (object && mat) await paint(object, mat); return object; };
      const put = async (name, mat, shapes, {at: p = [0, 0, 0], smooth = 35} = {}) => { await clear(name); const {uvs, positions: v, faces} = join(shapes), lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9]; v.forEach((n, i) => { lo[i % 3] = min(lo[i % 3], n); hi[i % 3] = max(hi[i % 3], n); });
        const c = [(lo[0] + hi[0]) / 2, lo[1], (lo[2] + hi[2]) / 2]; return add('model.createMesh', {name, positions: v.map((n, i) => n - c[i % 3]), faces, cornerUvs: uvs, smoothAngle: smooth, position: xyz(p.map((n, i) => n + c[i]))}, mat); };
      const at = (s, position = [0, 0, 0], rotationDeg = [0, 0, 0], scale = 1) => G.transform(join(s), {position, rotationDeg, scale}), times = (n, f) => Array.from({length: n}, (_, i) => f(i)), rnd = i => abs(Math.sin(i * 127.1 + 1) * 43758.5) % 1; const around = (n, s, start = 0) => times(n, i => at(s, [0, 0, 0], [0, start + i * 360 / n, 0])), row = (n, step, s) => times(n, i => at(s, step.map(v => v * i))); const grain = s => { const v = s.positions; s.uvs = s.faces.flatMap(f => { const [x, y, z] = [0, 1, 2].map(k => f.map(i => v[i * 3 + k])), area = (a, b) => abs(a.reduce((t, n, i) => t + n * b[(i + 1) % a.length] - a[(i + 1) % a.length] * b[i], 0)), n = [area(y, z), area(z, x), area(x, y)], k = n.indexOf(max(...n)); return x.flatMap((_, i) => [k ? x[i] : z[i], k === 1 ? z[i] : y[i]]); }); return s; };
      const curve = (p, k = 8) => p.flatMap((b, i) => { const a = p[max(0, i - 1)], c = p[i + 1], d = p[min(p.length - 1, i + 2)]; return c ? times(k, j => { const t = j / k; return b.map((v, q) => min(max(v, c[q]), max(min(v, c[q]), 0.5 * (2 * v + (c[q] - a[q]) * t + (2 * a[q] - 5 * v + 4 * c[q] - d[q]) * t * t + (3 * v - a[q] - 3 * c[q] + d[q]) * t * t * t)))); }) : [b]; }); const turned = (p, {edge, seams = [], sides = 96, hollow} = {}) => { const R = max(...p.map(q => q[0])); edge ??= R * 0.02; p = p.map(q => [...q]); if (hollow) return grain(G.lathe(edge ? G.fillet2d(p, edge, 3) : p, sides, {closedProfile: true}));
        if (p[0][0]) p.unshift([0, p[0][1]]); if (p.at(-1)[0]) p.push([0, p.at(-1)[1]]); const way = (a, b) => Math.atan2(b[1] - a[1], b[0] - a[0]); p = G.fillet2d(p, p.map((q, i) => q[0] && abs(Math.sin((way(p[i - 1], q) - way(q, p[i + 1])) / 2)) > 0.2 ? edge : 0), 3);
        for (const y of seams) { const i = p.findIndex((q, i) => i && (q[1] - y) * (p[i - 1][1] - y) < 0); if (i > 0) { const [a, b] = [p[i - 1], p[i]], r = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]), g = R * 0.008 * Math.sign(b[1] - a[1]); p.splice(i, 0, [r, y - g], [r - abs(g), y - g / 2], [r - abs(g), y + g / 2], [r, y + g]); } } return grain(G.lathe(p, sides)); };
      const skin = (p, y0, y1, {wide = 360, turn = 0, lift = 0.02} = {}) => { const rad = y => { const i = max(1, p.findIndex((q, i) => i && (q[1] - y) * (p[i - 1][1] - y) <= 0)), [a, b] = [p[i - 1], p[i]]; return b[1] === a[1] ? max(a[0], b[0]) : a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]); }, ys = [y0, ...p.map(q => q[1]).filter(y => y > y0 && y < y1).sort((a, b) => a - b), y1];
        const cut = [...ys.map(y => [rad(y) + lift, y]), ...ys.map(y => [rad(y) - lift, y]).reverse()], closed = wide >= 360, n = max(3, Math.ceil(wide / 3.75)); return G.loft(times(closed ? n : n + 1, i => { const a = (turn - wide / 2 + wide * i / n) * PI / 180; return cut.map(([r, y]) => [r * Math.sin(a), y, r * Math.cos(a)]); }), {closed}); };
      const circle = (r, n = 48) => times(n, i => [Math.cos, Math.sin].map(f => r * f(2 * PI * (i + 0.5) / n))); const plate = (o, t, {edge = t * 0.2, round, holes} = {}) => { if (round) o = G.fillet2d(o, round, 8); if (holes) return grain(G.transform(G.extrudeWithHoles(o, holes, t), {position: [0, 0, t / 2], rotationDeg: [-90, 0, 0]}));
        let q; try { q = edge && G.offset2d(o, -edge); } catch {} const z = (o, z) => o.map(([x, y]) => [x, y, z]), h = t / 2, e = min(edge, h * 0.9); return grain(G.loft(q ? [z(q, -h), z(o, e - h), z(o, h - e), z(q, h)] : [z(o, -h), z(o, h)])); };
      const box = (width, height, depth, round = min(width, height, depth) * 0.06) => grain(round ? G.block({width, height, depth, corner: round = min(round, 0.33 * min(width, height, depth)), edge: round}) : G.box(width, height, depth, {origin: 'base'})), ball = (r, squash = 1) => G.transform(G.sphere(r, {segments: 64, rings: 32}), {scale: [1, squash, 1]}); const pipe = (p, r, {bend = 4 * r, sides = 24, closed} = {}) => { const to = (a, b) => { const l = hypot(...a.map((v, i) => v - b[i])), t = min(bend / l, 0.5); return a.map((v, i) => v + (b[i] - v) * t); };
        if (!closed && bend) p = p.flatMap((b, i) => { if (!i || i === p.length - 1) return [b]; const a = to(b, p[i - 1]), c = to(b, p[i + 1]), u = a.map((v, q) => b[q] - v), w = c.map((v, q) => v - b[q]), n = 1 + Math.ceil(7 * Math.acos(max(-1, min(1, u.reduce((s, v, q) => s + v * w[q], 0) / hypot(...u) / hypot(...w))))); return times(n + 1, j => b.map((v, q) => a[q] * (1 - j / n) ** 2 + 2 * v * j / n * (1 - j / n) + c[q] * (j / n) ** 2)); }); return G.tube(p, r, {sides, closed, capped: !closed}); };
      const truss = (height, width, {bays = Math.round(height / width), bar = width * 0.04} = {}) => { const c = (i, k) => { const [x, z] = [[1, 1], [-1, 1], [-1, -1], [1, -1]][k % 4]; return [x * width / 2, i * height / bays, z * width / 2]; }, b = (p, q, r) => pipe([p, q], bar * r, {sides: 10});
        return times(4, k => [b(c(0, k), c(bays, k), 1), times(bays + 1, i => [b(c(i, k), c(i, k + 1), 0.7), i < bays && [b(c(i, k), c(i + 1, k + 1), 0.5), b(c(i, k + 1), c(i + 1, k), 0.5)]])]); };
      const bolts = (n, r, s) => around(n, at(G.lathe([[0, 0], [s * 0.58, 0], [s * 0.58, s * 0.28], [s * 0.48, s * 0.36], [0, s * 0.36]], 6), [r, 0, 0])); const body = (rows, {k = 8, sides = 48, band, belt, deck, lift = 0.015} = {}) => { let p = curve(rows.map(([x, lo, hi, w, square = 2]) => [x, lo, hi, w, square]), k); if (band) { const cross = x => { const i = max(1, p.findIndex((r, i) => i && (r[0] - x) * (p[i - 1][0] - x) <= 0)), [a, b] = [p[i - 1], p[i]]; return a.map((v, q) => v + (b[q] - v) * (x - a[0]) / (b[0] - a[0])); }, [from, to] = band; p = [cross(from), ...p.filter(r => r[0] > from && r[0] < to), cross(to)]; }
        const e = (v, k) => Math.sign(v) * abs(v) ** k, on = ([x, lo, hi, w, q], a, l) => { const c = e(Math.cos(a), 2 / q), h = hi - lo; return [x, deck ? hi + (c > 0 ? l : (h + l) * c) : lo + h / 2 + (h / 2 + l) * c, (w / 2 + l) * e(Math.sin(a), 2 / q)]; }, loft = f => G.loft(p.map(f));
        return grain(belt ? join([1, -1].map(k => loft(r => { const [a, b] = belt.map(t => Math.acos(e(deck ? t - 1 : 2 * t - 1, r[4] / 2))), arc = l => times(7, i => on(r, k * (a + (b - a) * i / 6), l)), ring = [...arc(-lift), ...arc(lift).reverse()]; return k > 0 ? ring : ring.reverse(); }))) : loft(r => times(sides, i => on(r, 2 * PI * (i + 0.5) / sides, band ? lift : 0)))); };
      const cut = async (name, shapes) => { for (const target of (await find(name)).ids) await go('model.boolean', {target, tool: await put('Cutter', 0, shapes), operation: 'subtract'}); }; const mod = async (name, ...steps) => { for (const object of (await find(name)).ids) for (const s of steps) await go('model.addModifier', {object, ...s}); }; const text = async (name, mat, words, {size = 1, depth = size * 0.1, at: [x, y, z] = [0, 0, 0], turn = 0, wrap} = {}) => { await clear(name); const object = await add('model.createText', {text: words, name, fontSize: size, depth, bevel: depth * 0.15, fontFamily: 'Arial', align: 'center', position: {x, y, z}}, mat); if (!object) return;
        let a = turn * PI / 180; if (wrap) { const w = (await bounds(object)).size.x; await go('model.addModifier', {object, kind: 'bend', axis: 'x', toward: 'z', angle: -w / wrap}); a -= w / wrap / 2; x += w / 2 * Math.cos(a) + wrap * Math.sin(a); z += wrap * Math.cos(a) - w / 2 * Math.sin(a); } await go('scene.setTransform', {object, position: {x, y, z}, rotation: {x: 0, y: a, z: 0}}); };
      const size = async (...names) => { names = names.flat().filter(Boolean); const f = await Promise.all(names.map(find)), lost = names.filter((_, i) => !f[i].ids.length), mine = f.flatMap(f => f.ids), o = (await all()).filter(o => !/camera|light/.test(o.type) && o.name !== 'Ground');
        if (lost.length) console.log('NO part ' + lost.join(', ') + '. There are: ' + o.filter(a => !o.some(b => b.parentId === a.id)).map(a => (a.parentId ? o.find(b => b.id === a.parentId)?.name + '/' : '') + a.name).join(', ').slice(0, 400));
        const b = (await Promise.all((mine.length ? mine : o.filter(o => !o.parentId).map(o => o.id)).map(async id => ({id, ...await bounds(id)})))).filter(b => mine.length || b.size.x < 500), e = (k, f) => AX.map(a => f(...b.map(b => b[k][a]))), lo = e('min', min), hi = e('max', max); return {ids: b.map(b => b.id), lo, hi, mid: lo.map((v, i) => (v + hi[i]) / 2), dim: hi.map((v, i) => v - lo[i])}; };
      const LIGHT = {day:['sunflowers_puresky',0.65,38,-25,4.8,'#ffe9cc'],evening:['sky',1.8,6,222,4,'#ff9d5c',0.2],night:['color:#0a1328',1.5,38,60,1,'#a9c0ff',0.3],studio:['studio_small_09',0.9,50,35,1.6,'#ffffff']}; const stage = async ({light = 'day', ground, sea, y = 0, world} = {}) => { const {dim} = await size(), s = max(1, ...dim), studio = light === 'studio', [environment, environmentIntensity, sunElevation, sunAzimuth, sunIntensity, sunColor, exposure = 0] = LIGHT[light], bowl = G.lathe([[0, y], ...times(12, i => [3 * s + s * Math.sin(i * PI / 22), y + s - s * Math.cos(i * PI / 22)]), [4 * s, y + 5 * s]], 96); bowl.faces.forEach(f => f.reverse()); await clear('Ground'); await go('scene.ocean.set', {enabled: false});
        const g = await put('Ground', studio ? {color: '#e4e7eb', roughness: 0.85} : ground || (sea ? 'sand' : 'grass'), studio ? grain(bowl) : at(box(1200, 0.2, 1200, 0), [0, y - (sea ? 12 : 0.2), 0]), {smooth: 60, at: [0, studio && ground ? -s / 300 : 0, 0]}); if (studio) { await go('scene.setRenderVisibility', {objects: [g], rays: {shadow: false}}); if (ground) await put('Ground/Floor', ground, turned([[3 * s, y - s / 300], [3 * s, y]], {edge: 0})); }
        await go('scene.setWorld', {environment, environmentIntensity, environmentBackground: !studio, sunMode: 'on', sunElevation, sunAzimuth, sunIntensity, sunColor, exposure, fogMode: 'none', environmentBackgroundBlur: 0, sky: {turbidity: 4, clouds: 0.3, cloudScale: 1.5, cloudSpeed: 0}, ...world}); if (sea) await go('scene.ocean.set', {preset: sea, level: y}); await go('view.setViewportQuality', {shadows: 'high', ao: true}); };
      const tidy = async overlays => { await go('scene.setMaterialsOpen', {open: false}); await go('scene.select', {objects: []}); await go('view.setOverlays', {overlays}); };
      const shot = async (of, {from = [0.6, 0.1, 1], fill = 0.88, lens = 45, name = 'Hero view'} = {}) => { const {ids, lo, mid, dim} = await size(of), d = 3 * max(...dim) / hypot(...from), p = mid.map((v, i) => v + from[i] * d); await clear(name); p[1] = max(p[1], lo[1] + 0.04 * dim[1]);
        await go('scene.createCamera', {name, position: xyz(p), target: xyz(mid), focalLength: lens}); await go('scene.frameWithCamera', {camera: name, objects: ids, fill}); await go('scene.lookThrough', {camera: name}); await tidy(true); };
      const look = async (of, angles = ['front', 'right', 'iso', 'isoBack']) => { const objects = of && (await size(of)).ids, t = Date.now(); let r, last; if (!of) await tidy(true); await rest(pace.first); while (Date.now() - t < pace.last) { r = of ? await go('viewport.inspect', {objects, angles, size: 'large'}) : await go('viewport.screenshot'); if (!r.imageBase64 || r.imageBase64 === last) break; last = r.imageBase64; await rest(250); } if (last) console.log('IMG[' + last + ']IMG'); };
      const turn = async (of, {yaw = 30, pitch = 12} = {}) => { const g = (await tops()).find(o => o.name === 'Ground'), h = g && (await bounds(g.id)).size.y, k = 5 * max(...(await size()).dim) / h; if (!g && L.mine) await stage({light: 'studio'}); if (h > 1 && k > 1.2) await go('scene.setTransform', {object: g.id, scale: xyz([k, k, k].map(k => k * g.trs.scale.x))}); await go('scene.lookThrough', {}); await tidy(false); await go('view.setAxis', {view: 'front', yaw: (yaw + 540) % 360 - 180, pitch}); const {ids} = await size(of); for (const ms of [500, 200 + pace.first]) { await go('view.frameSelection', {objects: ids}); await rest(ms); } console.log('LIVE VIEW of ' + ([of].flat().join(', ') || 'everything') ); };
      const check = async () => { const o = await Promise.all((await all()).filter(o => o.type === 'mesh').map(async o => ({...o, ...await bounds(o.id)}))), air = o.filter(a => a.name !== 'Ground' && !o.some(b => a.id !== b.id && AX.every(k => a.min[k] < b.max[k] + 0.01 && a.max[k] > b.min[k] - 0.01))); console.log(o.length + ' objects, ' + (air.length ? 'in the air, touching nothing: ' + air.map(o => o.name).join(', ') : 'nothing hangs in the air')); };
      return {G, go, all, tops, named, find, clear, paint, add, put, at, times, rnd, around, row, curve, turned, skin, circle, plate, box, ball, pipe, truss, bolts, body, cut, mod, text, size, stage, shot, turn, look, check, join, pace};
    });
    Back: "base kit ready". It stays in this browser, the next time you do not send it. "not copied exactly": send it once more, copied whole.
3. A new scene, unless the request is about the scene that is open:
    run_script {"id": 1, "type": "action", "value": "return await mxNew()"}
    Back: "new scene". "unsaved work": `click` "Save scene", then send it again. In a scene of the person's own leave this out: `clear()` empties nothing there and `turn` leaves the light and the ground as they are.
4. From then on every call is `return await mx(async () => { ... })`. The function runs inside the app, where every tool of the kits is there by its name. What a call sets with `const` (`const red = ...`, `const leg = x => ...`) is still there in the next calls, but not an answer (`const r = await ...`). Give no constant the name of a tool (size, body, row, text). What `console.log(...)` prints comes back, 900 characters at most.
5. The answers:
    - "NOT SENT, ...": nothing was built. Do what it says, then send the call again.
    - "NO <command>: ...": a refusal, it says what the command accepts. The rest of the call did run.
    - "ERROR ...": a fault in your script, what came after it did not run. "pillow is not defined": the kit that has it was not sent. "red is not defined": a constant of an earlier block, put its `const` line into this call.
    - "still running" (a library picture is loaded for the first time, or smoke or cloth is computed): send "return await mxOut()" until it is done, before any other call.
    - "mx is not defined": the page was loaded anew. Send the page script again, not step 3, and go on where you were. If the scene is empty then, your work is not lost: `click` "Menu", "File", "Open scene…", then "Open in Studio — ..." of the first one, the newest.
6. Each call is one step for the app's Undo button. The app saves by itself half a minute after a change.
7. A window "You're out of cloud storage" covers the picture: `click` "Keep building free". The calls work all the same, but the scene is saved on this device only: say so at the end. Never "Upgrade", "Free up space", "Mixos AI" or an entry with "AI" or "(paid)" in its name: they cost the person money, credits or saved work.
</start>

<image_judgement>
One big call that draws everything at once comes out rough, and nobody can say where the fault is. So start small and add component by component, each one right before the next one comes.
1. One call is one component: one thing, or a few small ones that belong together (the windows with their rims and bolts). First the biggest one alone (the hull), then what hangs on it (fins, feet), then the middle ones (windows, doors), then the small ones (seams, letters), at the end light and camera. A fault is put right before the next component comes. More than 8 parts in one call are refused.
2. Each of these calls ends with `await turn('Rocket')`. The screenshot then shows nothing but the live picture of it. `turn('Rocket/Engine')` goes close to one part, `turn(['Rocket', 'Site/Tower'])` takes in both. `turn('Rocket', {yaw: 180, pitch: 12})` begins from another side: yaw 0 is the front, 90 the right, 180 the back, 270 the left, 30 without it; pitch is how far from above. Only a block with a landscape, smoke or the camera ends with `look()`: judge that picture too, it cannot be turned.
3. Judge the picture by eye, in this order. Name what you see, with numbers, never only "looks good":
    1. Count: how many pieces of this component do I see, how many must there be?
    2. Outline: next to the real thing, is it too thick, too thin, too short, too straight?
    3. Joints: does every piece touch what it hangs on? A gap, a piece in the air, a piece that comes out on the other side?
    4. Surface: a dark spike, a corner on what should be round, two faces that flicker into each other?
    5. Colour: the right one, set off from its neighbour, the pattern not too big?
    6. What does this component have in reality that is missing here? Later components do not count.
4. Turn it, then judge again. What is right from the front is often wrong from behind, so every component is turned at least once, the next one is refused before ("NOT SENT"):
    ground_drag {"from_x": 500, "from_y": 500, "to_x": 700, "to_y": 500} - hold the live picture and carry it to the side: the other side comes to the front
    ground_drag {"from_x": 500, "from_y": 450, "to_x": 500, "to_y": 600} - down: seen from above. Up: seen from low down
    While a picture is up all buttons of the app are hidden: `click` "Close picture" before you use one. After that, or after another call, `await turn('Rocket')` brings the live picture back.
5. The screenshot is gone in the next step, only your `memory` stays. So after every picture `memory` says three things: what is right and must stay, what is wrong (what, where, how much), what fixes it (the number or the shape to change):
    1. "Did: put the fins - worked. Right: the hull is slim and smooth, four red fins. Wrong: the fins are thin as paper, the two on the right do not touch the hull. To fix: plate 0.36 instead of 0.1, inner edge at x 1.35 instead of 1.7. Next goal: send Rocket/Fins again, then turn it."
    2. "Did: sent Rocket/Fins again, turned it to the back - worked. Right: four fins, thick, all in the hull, from the front and from behind. Wrong: nothing. To fix: nothing. Next goal: Rocket/Feet under the tips of the fins, then turn it."
6. Fix only what is wrong: send that one `put` again with the better number, the same name takes the place of the old one, all the rest stays. What `cut` or `mod` did to this part is gone then, send them again too. Look from the side where you saw the fault (`yaw`). The same fault twice: do not turn at the same number again, take another shape (<shapes>, <fix>). After three tries take the simpler shape and go on.
7. At the end two calls more, each with a picture of its own. Camera and saving are refused before that ("NOT SENT"):
    1. The whole thing from four sides: `await check(); await look('Rocket')`. Judge every side as before. A fault is put right, then look again.
    2. The picture for the person: the light (`stage`), the camera (`shot`) and `look()`, see <stage>. When it is right, `await go('scene.save', {name: 'Red rocket'})` gives the scene this name; a scene of the person's own keeps the name it has.
</image_judgement>

<think>
Before the first component think the whole thing through, short:
1. What is it, how big is it in metres (a cup 0.09, a chair 0.9 high, a van 4.5 long, a lighthouse 18 high)? y is up and the ground is y 0. x goes to the right, z towards the person. People, houses and sofas look to +z, vehicles, boats and planes drive to +x.
2. Which of the <templates> is nearest? A template is there to be changed: colours, numbers, proportions, name as the request wants them, parts left out and added. No template: take the shapes of the nearest parts.
3. The components from big to small, 3 to 7 of them: they are the lines of your to-do list. For each: the shape, its size, where it touches the others.
4. Few materials: one main colour, a second one, one metal, one dark. Where does the light come from?
"A street lamp, 4 m high. 1. Foot: `turned`, 0.27 wide at the ground, narrow at 0.75, a ring of bolts. 2. Pole: `pipe` from the foot to y 4 with a bend to x 0.75, a thin brace, three brass rings where the parts meet. 3. Shade: a hollow `turned` cone at the end of the pole, a glowing ball in it. 4. The whole from four sides. 5. Evening light, paving, camera. Dark green iron, brass." Its first call:
    return await mx(async () => {
      await clear();
      const iron = 'glossy-plastic #1f4a3a', brass = 'metal #c79a3f';
      await put('Lamp/Foot', iron, [turned([[0.27, 0], [0.27, 0.06]]), turned(curve([[0.2, 0.06], [0.12, 0.3], [0.07, 0.6], [0.055, 0.75]])), at(bolts(8, 0.235, 0.04), [0, 0.06, 0])]);
      await turn('Lamp');
    })
The next ones, each in a call of its own, the first two turned and judged from both sides:
    await put('Lamp/Pole', iron, pipe([[0, 0.7, 0], [0, 4, 0], [0.75, 4, 0], [0.75, 3.75, 0]], 0.04, {bend: 0.35})); await put('Lamp/Brace', iron, pipe(curve([[0.03, 3.2, 0], [0.25, 3.3, 0], [0.4, 3.55, 0], [0.42, 3.98, 0]]), 0.016)); await put('Lamp/Rings', brass, [0.72, 2.1, 3.2].map(y => at(turned([[0.062, 0], [0.062, 0.07]]), [0, y, 0]))); await turn('Lamp');
    await put('Lamp/Shade', iron, at(turned([[0.04, 0.24], [0.08, 0.2], [0.32, 0], [0.305, 0], [0.07, 0.18], [0.04, 0.2]], {hollow: true, edge: 0.004}), [0.75, 3.56, 0])); await put('Lamp/Bulb', 'glow #ffdf9a', at(ball(0.1), [0.75, 3.62, 0])); await turn('Lamp/Shade');
    await check(); await look('Lamp');
    await add('scene.createLight', {kind: 'point', name: 'Lamp light', color: '#ffd08a', intensity: 60, position: {x: 0.75, y: 3.45, z: 0}}); await stage({light: 'evening', ground: {lib: 'PavingStones046', tile: 2}}); await shot('Lamp'); await look();
</think>

<shapes>
`await put(name, material, shapes, {smooth, at})` puts ONE object into the scene, made of one shape or of a list of them. 'Rocket/Fins' is the part "Fins" of the group "Rocket"; the same name again replaces it. smooth: 35 by itself, edges stay edges; 60 for bodies, 180 for all that is soft or round. at: [x, y, z] moves it all.
1. `turned([[radius, y], ...], {edge, seams, hollow, sides})`: everything round, a line from its foot to its top turned about the upright axis: hull, foot, cup, wheel, lamp. edge: how round its corners are. seams: [3.4, 6.4], fine grooves at these heights. hollow: true: the line goes once round the cross-section of a ring or a wall (tyre, rim, cup).
2. `curve([[x, y], ...])`: the same points with a smooth line through them, for `turned`, `plate` and `pipe`.
3. `plate([[x, y], ...], thickness, {round, edge, holes})`: a flat piece cut along an outline that you see from the front: fin, wing, door, window. Half of its thickness lies before z 0, half behind. round: its corners. edge: how far its rim is bevelled, a fifth of the thickness by itself, 0 for a piece that cuts. holes: [[[x, y], ...], ...], the rim is sharp then.
4. `box(width, height, depth, round)`: stands on its underside, its middle at 0. round: 0 for walls.
5. `ball(r, squash)`: its centre at 0. 0.5 is half as high.
6. `pipe([[x, y, z], ...], r, {bend, closed, sides})`: tube, cable, leg, rail, ring. bend: the radius of its corners. A ring: `pipe(circle(0.5).map(([x, z]) => [x, 0, z]), 0.05, {closed: true})`. A spring: `pipe(times(192, i => [0.42 * Math.cos(i * Math.PI / 12), 0.009 * i, 0.42 * Math.sin(i * Math.PI / 12)]), 0.06, {bend: 0})`.
7. `body([[x, bottom, top, width, square], ...], {deck, band, belt})`: a long body from cross-sections along x: plane, boat, car, fish. square: 2 is an ellipse, 4 nearly a box. deck: true is a boat hull, flat on top. A stripe is a `put` of its own with the same cross-sections: band: [x1, x2] goes round the body between these two x, belt: [0.6, 0.7] runs along both sides, 0 is the bottom, 1 the top.
8. `skin(line, y1, y2, {wide, turn, lift})`: a thin layer over a `turned` body: stripe, hatch, checks. wide: degrees of the circle. turn: where its middle is, 0 the front, 90 the right. lift: how far it stands out, 0.02 by itself.
9. `truss(height, width, {bays, bar})`: a lattice tower or arm. `bolts(n, radius, size)`: a ring of bolts. `circle(r, n)`: an outline, n = 6 is a hexagon.
10. `await text(name, material, 'ARES 7', {size, depth, at: [x, y, z], turn, wrap})`: letters to the front, on their underside. wrap: 2.1 lays them round a body of this radius, `at` is then its axis.
Place and repeat: `at(shape, [x, y, z], [tilt, turn, roll], scale)` moves a shape, the angles in degrees, roll first. tilt 15 leans its top to the front, -15 to the back, -90 lays a plate flat, its y then goes to the back. turn 90 turns its front to the right. roll -90 lays an upright thing down to the right. `around(4, shape, 45)`: 4 copies in a circle, the first at 45 degrees. `row(8, [0, 2.4, 0], shape)`: 8 copies, each one step further. `times(5, i => ...)`: a list of 5. `rnd(i)`: a number from 0 to 1, always the same for the same i. `await size('Rocket')`: {lo, hi, mid, dim}, each a list [x, y, z], to put one thing exactly on another: `(await size('Rocket')).hi[1]` is its top.
Change what stands: `await cut('Rocket/Hull', shapes)` takes these shapes out of it (hole, socket, notch). `await mod('Chair/Back', {kind: 'subdivide', levels: 3, creaseAngle: 30}, {kind: 'bend', axis: 'y', toward: 'z', angle: 0.5})` bends it, in radians: axis is the way it is long, toward where it bends to, its lower or left end stays; also {kind: 'twist', axis: 'y', angle: 1.5} and {kind: 'taper', axis: 'y', factor: 0.4}. `await clear('Lamp/Brace')` takes a part away, `await clear()` empties the whole scene.
</shapes>

<materials>
1. A word with a colour: 'glossy-plastic #c4212b'. The words: matte, plastic, glossy-plastic (paint of cars, rockets, toys), ceramic, rubber (black), glass (tint it: 'glass #9fd3c7'), frosted-glass, metal (mirror), brushed-metal, steel, rough-metal (cast), gold, copper, and glow #ffb04a, which shines in this colour.
2. A word for a real surface: wood (old planks), oak (light, fine), walnut (red-brown), leather (cognac), marble (light grey), denim, linen (light blue), teddy (cream, fluffy), bark, rock, grass, sand. A colour behind it tints it, darker only: 'grass #c3c4a0'.
3. From the library: {lib: 'Bricks005', tile: 1.6}, tile is how many metres the picture covers: small things need a small tile. All of these were seen on 2026-12-29:
    - Fabrics (0.4): ph_ribbed_corduroy sage green (0.6), ph_waffle_pique_cotton mustard yellow, ph_cotton_jersey powder pink, ph_jersey_melange blue, curated-v1-realistic-material-knit-2 white knit, ph_knitted_fleece dark brown, ph_terry_cloth royal blue, ph_gingham_check green and white, ph_curly_teddy_checkered teal and cream, ph_wool_boucle plaid tweed, ph_jogging_melange light grey (rugs).
    - Wood: ph_rosewood_veneer1 dark red and shiny (1.2), mixos_reeded_oak fluted (1), WoodFloor051 floor boards (2), WoodFloor007 parquet (1.5). Leather: Leather009 black and quilted, Leather012 white and quilted, Leather020 red (1). Marble: Marble016 black with white veins, Marble009 black (1.5). Terrazzo001 white terrazzo (1). Wicker005 basket (0.6). ph_rusty_metal copper-coloured shutter (1.5).
    - Walls: Bricks005 red brick (1.6), ph_whitewashed_brick cream brick (2), Concrete034 clean white plaster (3), ph_yellow_plaster ochre plaster (2), ph_stone_wall light rubble (2), WoodSiding001 dark boards (2), WoodSiding008 brown slats (2). Roofs: ph_clay_roof_tiles_02 red (2), ph_grey_roof_tiles dark (2), ph_reed_roof_03 thatch (1.5).
    - Ground: Concrete003 grey slabs (3), PavingStones046 light cobbles (2), Gravel004 grey gravel (2), Asphalt010 road (4), ph_forest_floor leaves (1.5). Hedges: Grass001 (2). Snow is plain: 'matte #f4f7fb'.
    - Another one: `const r = await go('scene.listAssets', {kind: 'material', search: 'tiles'}); console.log(r.observation)`.
4. Free: {color: '#e8c860', roughness: 0.9, metalness: 0, opacity: 1}.
</materials>

<stage>
1. `await stage({light, ground, sea, y})`: light, sky and ground. `turn` calls it by itself with the studio when there is no ground yet. What goes below y 0 (a boat, y 0 is its waterline) needs a lower floor first: `await stage({light: 'studio', y: -1.2})`.
    - light: 'studio' (a light grey room, for one thing on its own), 'day' (blue sky, meadow), 'evening' (warm, a low sun, in the picture when `shot` looks from about [0.6, 0.06, 1]), 'night' (dark blue, for lamps, fire, stars).
    - ground: a material, 'grass' without it. In the studio it is a round floor in the light grey room (a wooden one for furniture: {lib: 'WoodFloor051', tile: 2}), without it the floor is as grey as the room. y: how high the ground lies. sea: 'calm' | 'breezy' | 'openSea' | 'storm' | 'tropical' | 'lake' puts water at y instead.
    - world: {exposure: -0.6} darker, {exposure: 0.5} brighter, it counts in doublings; {sunElevation: 12, sunAzimuth: 40} moves the sun, 0 is in front of the scene, 90 on the right, 180 behind it.
2. `await shot('Rocket', {from: [0.6, 0.1, 1], fill: 0.88, lens: 45})`: the camera "Hero view", placed so that the thing fills this share of the picture. from: where it stands, seen from the thing: right, up, to the front. A flat thing wants more height (0.4), a tower less (0.06). lens: 28 wide for a scene, 45 for a thing.
3. `await look()`: what this camera sees, over the whole window. `await look('Rocket')`: four sides in one picture; `look('Rocket', ['back', 'top'])`: only these (front, back, left, right, top, bottom, iso, isoBack).
4. `await check()`: counts the objects and names those that touch nothing.
5. A lamp that lights the scene, the same name again replaces it: `await add('scene.createLight', {kind: 'point', name: 'Lamp light', color: '#ffd08a', intensity: 60, position: {x: 0, y: 3, z: 0}})`; 60 for a street lamp, 1200 for a lighthouse.
</stage>

<templates>
Things that were built with these numbers and looked right. Every numbered block is ONE component and ONE call: put it between `return await mx(async () => {` and `})`, judge its picture, turn it with `ground_drag`, judge again, put it right, and only then send the next block. Change what the request wants different before you send it. "kits:" says what must be there.

<rocket>
21 m high. kits: base.
1. The hull with its red nose, alone:
    await clear();
    const white = 'glossy-plastic #f1f1ec', red = 'glossy-plastic #c4212b', dark = 'glossy-plastic #1b1d22';
    const HULL = curve([[0, 20], [0.45, 19], [1.35, 16.2], [2.05, 12], [2.1, 8], [1.6, 3.4], [1.3, 2.4]]), rad = y => HULL.find(q => q[1] <= y)[0];
    await put('Rocket/Hull', white, turned(HULL, {seams: [3.4, 6.4, 9.8, 13.2]}));
    await put('Rocket/Nose', red, turned(HULL.filter(q => q[1] >= 16).map(([r, y]) => [r + 0.03, y])));
    await put('Rocket/Spike', 'metal', turned([[0.14, 19.6], [0.1, 20.2], [0.03, 21.4]]));
    await turn('Rocket');
   Judge: slim, about five times as high as wide, the widest place below the middle, one smooth line up to the point.
2. Fins and feet:
    await put('Rocket/Fins', red, around(4, plate([[1.8, 7.8], [3.3, 5.6], [4.4, 2.8], [4.65, 0.9], [4, 0.9], [3.3, 2.5], [2.3, 3.3], [1.35, 3.4]], 0.36, {round: 0.5, edge: 0.3}), 45));
    await put('Rocket/Feet', 'brushed-metal', around(4, at([turned([[0.6, 0], [0.6, 0.12], [0.24, 0.3], [0.2, 1.3]]), at(bolts(8, 0.42, 0.09), [0, 0.12, 0])], [4.32, 0, 0]), 45));
    await turn('Rocket');
   Judge, from two sides: four fins, thick, all go into the hull; four feet flat on the ground, a fin ends in each.
3. The engine and the rings:
    await put('Rocket/Engine', 'brushed-metal', [turned([[1.2, 2.5], [1.2, 2.2], [0.7, 2]]), turned([[0.5, 2.1], [0.62, 2.1], [0.8, 1.6], [1.25, 0.8], [1.18, 0.8], [0.72, 1.6]], {hollow: true, edge: 0.01})]);
    await put('Rocket/Rings', 'metal', [skin(HULL, 15.9, 16.1, {lift: 0.07}), skin(HULL, 7.2, 7.32, {lift: 0.07}), skin(HULL, 3, 3.2, {lift: 0.07})]);
    await turn(['Rocket/Engine', 'Rocket/Feet'], {pitch: 3});
   Judge: a bell under the hull, open below, free of the ground; the ring lies round the hull without a gap.
4. Two rows of windows:
    const windows = s => [12.6, 10.4].map(y => around(3, at(s, [0, y, rad(y) - 0.06], [90, 0, 0])));
    await put('Rocket/Window rims', 'metal', windows(turned([[0.5, 0], [0.74, 0], [0.74, 0.16], [0.6, 0.24], [0.5, 0.16]], {hollow: true})));
    await put('Rocket/Window bolts', 'steel', windows(at(bolts(12, 0.67, 0.07), [0, 0.18, 0])));
    await put('Rocket/Window glass', 'glossy-plastic #123a5c', windows(ball(0.52, 0.42)));
    await turn('Rocket/Window rims', {yaw: 15, pitch: 5});
   Judge close up: the rims lie flat on the hull, twelve bolts in each, the glass bulges a little.
5. Stripe, checks, name and hatch:
    await put('Rocket/Band', red, skin(HULL, 6.6, 7.2));
    await put('Rocket/Checks', dark, [0, 1].map(k => around(10, skin(HULL, 14.3 + k * 0.7, 15 + k * 0.7, {wide: 18}), k * 18)));
    await text('Rocket/Label', 'matte #1b1d22', 'ARES 7', {size: 0.8, depth: 0.08, at: [0, 8, 0], wrap: 2.1});
    await put('Rocket/Hatch', 'glossy-plastic #e2e3de', skin(HULL, 3.9, 6, {wide: 34, lift: 0.05}));
    await put('Rocket/Hatch frame', 'brushed-metal', [skin(HULL, 3.8, 3.9, {wide: 37, lift: 0.07}), skin(HULL, 6, 6.1, {wide: 37, lift: 0.07}), ...[-17.5, 17.5].map(turn => skin(HULL, 3.8, 6.1, {wide: 2, turn, lift: 0.07}))]);
    await turn('Rocket', {yaw: 10});
   Judge: the name is easy to read, every letter lies on the hull; black and white take turns in the checks.
6. The whole thing from four sides: `await check(); await look('Rocket')`
   Judge: upright, the fins even all round, no side is empty, the name on the front.
7. The picture for the person: `await shot('Rocket', {from: [0.3, 0.06, 1]}); await look()`, or first the launch pad.
   Judge: the whole rocket is in the picture and fills its height, the name is easy to read.
</rocket>

<launch>
A pad with a tower for the rocket above, start with smoke and fire in front of mountains. kits: base, nature.
1. The pad under the rocket:
    const PAD = [[9, 0], [9, -0.5], [10.2, -0.5], [10.2, -1.2]], stripe = skin(PAD, -1.05, -0.62, {wide: 7.5, lift: 0.03}), rust = 'metal #b5341f';
    await stage({light: 'day', y: -1.2});
    await put('Site/Pad', {lib: 'Concrete034', tile: 4}, turned(PAD, {edge: 0.05})); await put('Site/Apron', {lib: 'Concrete003', tile: 3}, turned([[26, -1.3], [26, -1.12]]));
    await put('Site/Yellow', 'matte #e8b21c', around(24, stripe)); await put('Site/Black', 'matte #1b1d22', around(24, stripe, 7.5));
    await put('Site/Blast ring', 'rough-metal', [turned([[2.4, 0], [3.3, 0], [3.3, 0.14], [2.4, 0.14]], {hollow: true}), at(bolts(24, 2.85, 0.16), [0, 0.14, 0])]);
    await turn(['Rocket', 'Site/Pad']);
   Judge: the feet stand on the pad, not in it; yellow and black take turns round its rim.
2. The tower beside it:
    await put('Site/Tower', rust, at(truss(19, 2.6, {bays: 8, bar: 0.11}), [-7.2, 0, 0]));
    await put('Site/Floors', 'rough-metal', row(8, [0, 2.375, 0], at(box(2.9, 0.1, 2.9), [-7.2, 2.33, 0])));
    await put('Site/Arms', rust, [[12.9, 3.6], [8.9, 3.4]].map(([y, l]) => at(truss(l, 0.9, {bays: 4, bar: 0.05}), [-5.95, y, 0], [0, 0, -90])));
    await put('Site/Cabins', 'plastic #e9e9e4', [12.9, 8.9].map(y => at(box(1.1, 1.7, 1.7, 0.1), [-2.6, y - 0.85, 0])));
    await put('Site/Hoses', 'rubber', [[5.4, 0.5], [5.4, -0.2], [15, 0.2]].map(([y, z]) => pipe([[-5.9, y + 0.6, z], [-4.6, y - 0.7, z], [-3, y - 0.8, z], [-1.6, y, z]], 0.09, {bend: 1.4})));
    await put('Site/Mast', 'metal', pipe([[-7.2, 19, 0], [-7.2, 23.4, 0]], 0.06));
    await put('Site/Beacons', 'glow #ff3b2f', [[-7.2, 23.5, 0], [-5.9, 19.2, 1.3], [-8.5, 19.2, 1.3]].map(p => at(ball(0.16), p)));
    await turn(['Rocket', 'Site/Tower']);
   Judge: the arms reach from the tower to the cabins, the cabins touch the hull, the hoses hang through and end in both.
3. Floodlights:
    const lamps = s => [[7.6, 6.2, 235], [-3.4, 8.8, 160], [9.4, -3, 285]].map(([x, z, a]) => at(s, [x, 0, z], [0, a, 0]));
    await put('Site/Floodlights', 'plastic #2a2d33', lamps([pipe([[0, -1.2, 0], [0, 4.6, 0]], 0.09), at(box(1.5, 0.9, 0.3), [0, 4.3, 0], [-14, 0, 0])]));
    await put('Site/Lamp faces', 'glow #fff3d6', lamps(at(box(1.3, 0.7, 0.04), [0, 4.42, 0.14], [-14, 0, 0])));
    await turn(['Rocket', 'Site/Pad'], {yaw: 200});
   Judge: three lamps, their bright faces look at the rocket.
4. Mountains behind, and the camera:
    await mountain({name: 'Mountain', at: [-30, -1.5, -170], size: 260, height: 74}); await mountain({name: 'Ridge', at: [120, -1.5, -190], size: 220, height: 52, seed: 8});
    await shot(['Rocket', 'Site/Tower', 'Site/Pad'], {from: [0.42, -0.12, 1], lens: 40, fill: 0.98}); await look();
   Judge: the rocket stands free before the sky, the mountain beside it and not out of its top.
5. Fire and smoke:
    await put('Rocket/Flame', 'glow #ffb04a', turned(curve([[1.05, 0.95], [1, 0.6], [0.75, 0.1], [0.5, 0.02]])));
    await add('scene.createLight', {kind: 'point', name: 'Flame light', color: '#ff9440', intensity: 900, position: {x: 0, y: 0.7, z: 0}});
    await smoke({name: 'Smoke', at: [0, 0.05, -2], size: [28, 5.8, 18], source: 3.4}); await look();
   Judge: the smoke wells out to both sides, orange light under the engine, the name and the windows stay free. It covers the name: less height, further back.
</launch>

<plane>
A red biplane, 6.5 m long, its nose to +x. kits: base.
1. The hull with two stripes:
    await clear();
    const red = 'glossy-plastic #c4262e', cream = 'glossy-plastic #f3ead2', wood = 'wood', X = s => at(s, [2, 1.34, 0], [0, 0, -90]);
    const HULL = [[-3.6, 1.55, 1.78, 0.1], [-2.4, 1.2, 1.88, 0.46], [-0.7, 0.86, 1.95, 0.92, 2.6], [0.8, 0.74, 1.95, 1.06, 2.6], [2, 0.82, 1.86, 1.02]];
    await put('Plane/Hull', red, body(HULL), {smooth: 60}); await put('Plane/Stripes', cream, [[-2.2, -1.9], [-1.75, -1.6]].map(band => body(HULL, {band})), {smooth: 60});
    await turn('Plane');
   Judge: thick in front, thin at the tail, its back nearly straight, its belly rising to the tail.
2. Wings and tail:
    const wing = (chord, span, y, x) => at(plate([[chord / 2, -span], [chord / 2, span], [-chord / 2, span], [-chord / 2, -span]], 0.13, {round: chord * 0.42, edge: 0.05}), [x, y, 0], [-90, 0, 0]);
    await put('Plane/Wings', cream, [wing(1.1, 3.6, 2.85, 0.95), wing(1.05, 3.3, 1, 0.7), wing(0.7, 1.25, 1.7, -3.2)]);
    await put('Plane/Rudder', red, plate([[-2.6, 1.8], [-3.05, 2.55], [-3.5, 2.75], [-3.95, 2.4], [-3.95, 1.6], [-3.5, 1.55]], 0.09, {round: 0.16}));
    await turn('Plane');
   Judge, from two sides: two long wings one above the other, the lower one goes through the belly, the small one and the rudder sit on the tail. The upper wing still hangs in the air.
3. Struts and wires:
    await put('Plane/Struts', wood, [1, -1].map(k => [[2.5, 2.5], [0.42, 0.5]].map(([a, b]) => [[1.2, 1.3], [0.45, 0.6]].map(([p, q]) => pipe([[p, a > 1 ? 1.04 : 1.7, k * a], [q, 2.82, k * b]], 0.035)))));
    await put('Plane/Wires', 'metal', [1, -1].map(k => [[1.05, 0.5, 2.82, 2.5], [2.82, 0.5, 1.05, 2.5]].map(([a, p, b, q]) => pipe([[0.85, a, k * p], [0.85, b, k * q]], 0.008, {sides: 8}))));
    await turn('Plane', {yaw: 60});
   Judge: the struts end in both wings, none comes out above; the wires cross.
4. The nose:
    await put('Plane/Cowl', 'metal', X(turned([[0.44, -0.12], [0.55, -0.12], [0.56, 0.2], [0.5, 0.36], [0.42, 0.36]], {hollow: true, edge: 0.03})));
    await put('Plane/Engine', 'steel #3a3d42', X([turned([[0.2, 0], [0.2, 0.42]]), around(7, at(turned(times(9, i => [i % 2 ? 0.085 : 0.065, i * 0.03]), {edge: 0.002, sides: 20}), [0.16, 0.2, 0], [0, 0, -90]))]));
    await put('Plane/Propeller', wood, X(around(2, at(plate([[-0.06, 0], [0.06, 0], [0.12, 0.55], [0.07, 1.05], [-0.03, 1.1], [-0.1, 0.55]], 0.05, {round: 0.03}), [0, 0.5, 0], [24, 0, -90]))));
    await put('Plane/Spinner', 'metal', X(turned(curve([[0.16, 0.4], [0.15, 0.55], [0.02, 0.72]]))));
    await turn(['Plane/Cowl', 'Plane/Propeller'], {yaw: 60});
   Judge close up: seven cylinders in a round ring, the propeller before them, its two blades slanted against each other, the pointed cap in its middle.
5. The wheels:
    const wheels = s => [1, -1].map(k => at(s, [1.35, 0.34, k * 0.78], [k * 90, 0, 0]));
    await put('Plane/Tyres', 'rubber', wheels(turned([[0.22, -0.07], [0.34, -0.07], [0.34, 0.07], [0.22, 0.07]], {hollow: true, edge: 0.05}))); await put('Plane/Hubs', red, wheels(turned([[0.23, -0.05], [0.23, 0.05], [0.05, 0.09]])));
    await put('Plane/Gear', 'metal', [pipe([[1.35, 0.34, -0.8], [1.35, 0.34, 0.8]], 0.03), [1, -1].map(k => [1.7, 0.9].map(x => pipe([[1.35, 0.34, k * 0.62], [x, 0.95, k * 0.3]], 0.035))), pipe([[-3.3, 1.6, 0], [-3.55, 1.25, 0]], 0.03)]);
    await turn('Plane', {yaw: 40, pitch: 4});
   Judge: both wheels on the ground, the bars go from the axle into the belly.
6. Seats, rings and number:
    const seats = [0.05, -1.05].map((x, i) => [x, 1.945 - i * 0.03]);
    await put('Plane/Seats', 'matte #1d1512', seats.map(([x, y]) => at(ball(0.27, 0.12), [x, y, 0], [0, 0, 0], [1.25, 1, 1])));
    await put('Plane/Rims', 'matte #6b3f22', seats.map(([x, y]) => pipe(circle(0.27, 40).map(([a, b]) => [x + 1.25 * a, y + 0.02, b]), 0.035, {closed: true})));
    await put('Plane/Screens', 'glass', seats.map(([x, y]) => at(plate([[-0.22, 0], [0.22, 0], [0.16, 0.26], [-0.16, 0.26]], 0.015, {round: 0.05}), [x + 0.36, y, 0], [0, 90, 25])));
    for (const [i, c] of ['#f3ead2', '#27406b', '#c4262e'].entries()) await put('Plane/Rings ' + i, 'matte ' + c, [2.5, -2.5].map(z => at(turned([[0.42 - i * 0.13, 0], [0.42 - i * 0.13, 0.008 + i * 0.006]], {edge: 0.001}), [0.95, 2.915, z])));
    await text('Plane/Number', 'matte #f3ead2', '27', {size: 0.5, depth: 0.03, at: [-3.42, 1.9, 0.055]});
    await turn('Plane', {pitch: 35});
   Judge from above: two dark seats with a brown rim, a small pane before each, a ring on each upper wing, the number on the rudder.
7. The whole thing from four sides: `await check(); await look('Plane')`
   Judge: both sides alike, the wings level, the wheels lower than all the rest.
8. The picture for the person: `await shot('Plane', {from: [0.75, 0.32, 1], fill: 1}); await look()`
   Judge: propeller, both wings and the number are to be seen.
</plane>

<boat>
A sailing boat, 6 m long, its nose to +x, y 0 is the waterline. kits: base, nature.
1. The hull with its stripes and the keel, on a lower floor, since the keel goes below y 0:
    await clear(); await stage({light: 'studio', y: -1.15});
    const white = 'glossy-plastic #f4efe4', red = 'glossy-plastic #c4352b', HULL = [[-3, 0, 0.74, 1.3, 2.3], [-1.6, -0.25, 0.68, 1.85, 2.3], [0, -0.38, 0.66, 2.05, 2.3], [1.5, -0.28, 0.74, 1.5, 2.3], [2.5, 0, 0.88, 0.6, 2.3], [3, 0.45, 0.98, 0.08, 2.3]];
    await put('Boat/Hull', white, body(HULL, {deck: true}), {smooth: 60});
    await put('Boat/Stripes', red, [[0.6, 0.7], [0.8, 0.9]].map(belt => body(HULL, {deck: true, belt})), {smooth: 60});
    await put('Boat/Keel', red, plate([[-0.7, -0.25], [-0.5, -1.1], [0.5, -1.1], [0.9, -0.25]], 0.1, {edge: 0.03}));
    await turn('Boat');
   Judge: slim, its nose pointed and a little higher, flat on top; two even stripes on both sides; the keel goes into the hull.
2. The deck, an opening with seats, the rail:
    const well = at(box(1.7, 1.5, 1, 0), [-1.45, 0.28, 0]);
    await put('Boat/Deck', 'oak', body(HULL.map(([x, , top, w, q]) => [x * 0.985, top - 0.02, top + 0.02, w * 0.94, q]), {deck: true}));
    await cut('Boat/Hull', well); await cut('Boat/Deck', well);
    await put('Boat/Floor', 'oak', at(box(1.69, 0.04, 0.99, 0), [-1.45, 0.27, 0])); await put('Boat/Benches', 'walnut', [-0.36, 0.36].map(z => at(box(1.68, 0.2, 0.26, 0.02), [-1.45, 0.3, z])));
    await put('Boat/Coaming', 'walnut', at(plate([[-0.93, -0.58], [0.93, -0.58], [0.93, 0.58], [-0.93, 0.58]], 0.16, {holes: [[[-0.84, -0.49], [0.84, -0.49], [0.84, 0.49], [-0.84, 0.49]]]}), [-1.45, 0.74, 0], [-90, 0, 0]));
    await put('Boat/Rail', 'walnut', [[-1, 1].map(k => pipe(curve(HULL.map(([x, , top, w]) => [x, top + 0.03, k * (w / 2 - 0.02)])), 0.035)), pipe([[-3, 0.77, -0.63], [-3, 0.77, 0.63]], 0.035)]);
    await turn('Boat', {yaw: 30, pitch: 40});
   Judge from above: a wooden deck inside the rail, the seats lie deep in their opening, nothing sticks out of the hull.
3. The cabin:
    await put('Boat/Cabin', white, plate([[-0.53, 0.6], [1.5, 0.6], [1.2, 0.98], [-0.53, 1.06]], 1, {round: 0.08, edge: 0.05}));
    const ports = s => [-0.15, 0.35, 0.85].flatMap(x => [1, -1].map(k => at(s, [x, 0.85, k * 0.49], [k * 90, 0, 0])));
    await put('Boat/Port rims', 'metal #c79a3f', ports(turned([[0.07, 0], [0.1, 0], [0.1, 0.03], [0.07, 0.03]], {hollow: true, edge: 0.004}))); await put('Boat/Port glass', 'glossy-plastic #1d2b33', ports(ball(0.075, 0.3)));
    await put('Boat/Hatch', 'walnut', [at(box(0.04, 0.34, 0.44, 0.01), [-0.54, 0.66, 0]), at(box(0.5, 0.05, 0.5, 0.015), [-0.28, 1.03, 0], [0, 0, -2.6])]);
    await turn('Boat', {yaw: 35, pitch: 15});
   Judge: the cabin stands on the deck, three round windows on each side, lying flat on it.
4. Mast, boom, wires and sails:
    await put('Boat/Mast', 'oak', [pipe([[0.7, 0.6, 0], [0.7, 7.45, 0]], 0.05), at(ball(0.07), [0.7, 7.47, 0]), pipe([[0.7, 1.6, 0], [-2.15, 1.6, 0]], 0.042)]);
    await put('Boat/Stays', 'steel', [[[2.9, 0.95, 0], [0.7, 6.6, 0]], [[-2.85, 0.72, 0.4], [0.7, 7.35, 0]], [[0.6, 0.68, 0.86], [0.7, 6.6, 0]], [[0.6, 0.68, -0.86], [0.7, 6.6, 0]]].map(p => pipe(p, 0.012, {sides: 8})));
    await put('Boat/Mainsail', 'matte #f7f0e0', sheet([[-2.05, 1.7, 0], [0.62, 1.7, 0], [0.64, 7.1, 0]], 0.35)); await put('Boat/Jib', 'matte #cf4a35', sheet([[0.85, 1.35, 0], [2.65, 1.45, 0], [0.8, 6.2, 0]], 0.3));
    await turn('Boat');
   Judge, from two sides: the mast is upright and goes into the cabin, both sails bulge to one side and hang on mast and boom, the wires end in the deck.
5. Rudder, ropes and pennant:
    await put('Boat/Rudder', 'walnut', [plate([[-3.32, -0.7], [-2.98, -0.7], [-2.98, 0.88], [-3.14, 0.92], [-3.32, 0.1]], 0.06, {edge: 0.015}), pipe([[-3.07, 0.86, 0], [-2, 0.97, 0]], 0.025)]);
    await put('Boat/Ropes', 'matte #d8c7a0', [[[-1.95, 1.57, 0], [-2.5, 0.72, -0.3]], [[0.97, 1.39, 0], [-0.4, 0.68, 0.85]]].map(p => pipe(p, 0.014, {sides: 8})));
    await put('Boat/Pennant', red, sheet([[0.7, 7.2, 0], [-0.1, 7.3, 0], [-0.1, 7.34, 0], [0.7, 7.44, 0]], 0, {waves: 0.06}));
    await turn('Boat', {yaw: 210});
   Judge from behind: the rudder hangs on the stern, its handle reaches over the seats, the pennant flies from the top.
6. The whole thing from four sides: `await check(); await look('Boat')`
   Judge: both sides alike, the mast upright, nothing hangs beside the hull.
7. On the sea in the evening:
    await stage({light: 'evening', sea: 'calm'}); await shot('Boat', {from: [0.6, 0.08, 1], fill: 0.8, lens: 35}); await look();
   Judge: it floats, the water stands a little below the lower stripe, the sun beside the sails.
</boat>

<van>
A camper van, 4.5 m long, its front to +x. kits: base.
1. The body in two colours:
    await clear();
    const cream = 'glossy-plastic #f3ead7', teal = 'glossy-plastic #2b9c98';
    await put('Van/Body', teal, plate([[-2.2, 0.5], [2.15, 0.5], [2.25, 1.15], [1.95, 1.35], [1.6, 2.15], [-2.15, 2.15], [-2.25, 1.3]], 1.8, {round: 0.25, edge: 0.16}));
    await put('Van/Upper', cream, plate([[-2.24, 1.3], [1.98, 1.3], [1.61, 2.16], [-2.16, 2.16]], 1.82, {round: 0.2, edge: 0.16}));
    await turn('Van');
   Judge: all corners soft, a short nose, the front pane slants, the line between the colours runs level all round.
2. The windows:
    const glass = o => plate(o, 1.86, {round: 0.1, edge: 0.03}), night = 'glossy-plastic #1d2b33';
    await put('Van/Windows', night, [glass([[-1.95, 1.42], [-0.85, 1.42], [-0.85, 2], [-1.95, 2]]), glass([[-0.7, 1.42], [0.4, 1.42], [0.4, 2], [-0.7, 2]]), glass([[0.55, 1.42], [1.72, 1.42], [1.48, 2], [0.55, 2]])]);
    await put('Van/Windscreen', night, at(at(plate([[-0.76, 0], [0.76, 0], [0.7, 0.68], [-0.7, 0.68]], 0.05, {round: 0.12}), [0, 0, 0], [-23, 0, 0]), [1.93, 1.4, 0], [0, 90, 0]));
    await turn('Van', {yaw: 50});
   Judge: three windows on each side, the big pane lies on the slanted front and does not stand out of it.
3. The wheels:
    const wheels = s => [-1.35, 1.35].flatMap(x => [1, -1].map(k => at(s, [x, 0.42, k * 0.83], [k * 90, 0, 0])));
    await put('Van/Arches', 'rubber', [-1.35, 1.35].map(x => plate(times(17, i => [x + 0.5 * Math.cos(i * Math.PI / 16), 0.42 + 0.5 * Math.sin(i * Math.PI / 16)]), 1.84)));
    await put('Van/Tyres', 'rubber', wheels(turned([[0.26, -0.12], [0.42, -0.12], [0.42, 0.12], [0.26, 0.12]], {hollow: true, edge: 0.05})));
    await put('Van/Rims', 'metal', wheels([turned([[0.27, -0.1], [0.27, 0.06], [0.2, 0.03], [0.1, 0.1], [0, 0.12]]), at(bolts(5, 0.16, 0.035), [0, 0.06, 0])]));
    await turn('Van', {pitch: 5});
   Judge: four wheels on the ground, half in the body, a dark arch above each.
4. Lamps, bumpers and doors:
    const lamps = s => [-0.62, 0.62].map(z => at(s, [2.2, 0.95, z], [0, 0, -90]));
    await put('Van/Bumpers', 'metal', [2.27, -2.3].map(x => at(box(0.1, 0.16, 1.8, 0.04), [x, 0.5, 0])));
    await put('Van/Lamp rims', 'metal', lamps(turned([[0.14, 0], [0.19, 0], [0.19, 0.08], [0.14, 0.08]], {hollow: true}))); await put('Van/Lamps', 'glow #fff1cf', lamps(ball(0.14, 0.5)));
    await put('Van/Tail lamps', 'glow #d8261c', [-0.75, 0.75].map(z => at(box(0.06, 0.3, 0.14, 0.02), [-2.24, 0.85, z])));
    await put('Van/Handles', 'metal', [0.47, -0.78].map(x => at(box(0.2, 0.04, 0.05, 0.015), [x, 1.18, 0.91]))); await put('Van/Door lines', 'matte #1f6f6c', [[0.5, 0.62, 0.7], [1.75, 0.75, 0.6], [-0.78, 0.62, 0.7]].map(([x, y, h]) => at(box(0.015, h, 0.01, 0), [x, y, 0.9])));
    await turn('Van', {yaw: 50});
   Judge: two round lamps in their rims, a bumper in front and behind, a handle and thin lines for each door.
5. The rack with a board on the roof:
    await put('Van/Roof rack', 'steel', [[-0.75, 0.75].map(z => pipe([[-1.8, 2.3, z], [1.2, 2.3, z]], 0.025)), times(6, i => pipe([[-1.8 + i * 0.6, 2.3, -0.75], [-1.8 + i * 0.6, 2.3, 0.75]], 0.02)), [-1.5, 0.9].map(x => [-0.75, 0.75].map(z => pipe([[x, 2.1, z], [x, 2.3, z]], 0.025)))]);
    await put('Van/Surfboard', 'glossy-plastic #f0b429', at(plate(curve([[-1.3, 0], [-0.6, 0.27], [0.4, 0.27], [1.2, 0], [0.4, -0.27], [-0.6, -0.27], [-1.3, 0]]).slice(0, -1), 0.08), [-0.4, 2.37, 0.2], [-90, 0, 0]));
    await turn('Van', {pitch: 30});
   Judge: the rack stands on the roof with four feet, the board lies on the rack.
6. The whole thing from four sides: `await check(); await look('Van')`
   Judge: both sides alike, all wheels at the same height, lamps in front and behind.
7. The picture for the person: `await shot('Van', {from: [0.9, 0.3, 1]}); await look()`
   Judge: the front with its lamps and one side are to be seen, nothing is cut off.
</van>

<parts>
Machine parts: bolt, nut, washer, socket bolt, gears, bearing, spring, pipe with a wheel. Here 1 stands for about 5 cm. kits: base.
1. Bolts and nuts. `machine` takes an exact standard part from the app, params in millimetres:
    await clear();
    const machine = async (name, mat, [x, y, z], params, scale = 20) => { await clear(name); const id = await add('model.buildPart', {name, preview: false, ...params}); for (const o of (await all()).filter(o => o.parentId === id)) await paint(o.id, mat); await go('scene.setTransform', {object: id, position: {x, y, z}, scale: {x: scale, y: scale, z: scale}}); };
    await machine('Parts/Bolt', 'brushed-metal', [-2.6, 0, 0.5], {kind: 'bolt', screw: 'M12', lengthMm: 60, head: 'hex'});
    await machine('Parts/Nut', 'brushed-metal', [-1.7, 0, 1.2], {kind: 'nut', screw: 'M12'});
    await machine('Parts/Washer', 'steel', [-2.4, 0, 1.8], {kind: 'spacer', outerMm: 24, innerMm: 13, heightMm: 2.5});
    await put('Parts/Socket bolt', 'rough-metal', turned([[0.24, 1.5], [0.24, 1.18], [0.15, 1.18], [0.15, 0]], {edge: 0.02}), {at: [-3.4, 0, 1.1]}); await cut('Parts/Socket bolt', at(plate(circle(0.14, 6), 0.4), [-3.4, 1.45, 1.1], [90, 0, 0]));
    await turn('Parts', {pitch: 30});
   Judge: a thread on the bolt and in the nut, a six-sided hole in the round head.
2. Gears and a ball bearing:
    await machine('Parts/Gears', 'copper', [-0.5, 0, -0.9], {kind: 'gear', moduleMm: 4, teeth: 20, mateTeeth: 12, thicknessMm: 14, boreMm: 16, turning: false});
    await put('Parts/Bearing rings', 'metal', [turned([[0.65, 0], [0.8, 0], [0.8, 0.4], [0.65, 0.4], [0.7, 0.2]], {hollow: true, edge: 0.015}), turned([[0.3, 0], [0.5, 0], [0.45, 0.2], [0.5, 0.4], [0.3, 0.4]], {hollow: true, edge: 0.015})], {at: [-0.2, 0, 1.5]});
    await put('Parts/Bearing balls', 'metal', around(10, at(ball(0.12), [0.575, 0.2, 0])), {at: [-0.2, 0, 1.5]});
    await turn(['Parts/Gears', 'Parts/Bearing rings'], {pitch: 40});
   Judge from above: the teeth of the two gears reach into each other, ten balls run between two rings.
3. A spring, and a pipe with flanges and a wheel:
    await put('Parts/Spring', 'steel', pipe(times(192, i => [0.42 * Math.cos(i * Math.PI / 12), 0.07 + 1.7 * i / 191, 0.42 * Math.sin(i * Math.PI / 12)]), 0.06, {bend: 0, sides: 16}), {at: [2.1, 0, 1.2]});
    const flange = [turned([[0.62, 0], [0.62, 0.14], [0.32, 0.14], [0.32, 0.3]]), at(bolts(8, 0.48, 0.12), [0, 0.14, 0])];
    await put('Parts/Pipe', 'glossy-plastic #2f7d5b', [flange, pipe([[0, 0, 0], [0, 1.7, 0], [1.5, 1.7, 0]], 0.28, {bend: 0.6}), at(flange, [1.6, 1.7, 0], [0, 0, 90])], {at: [3.2, 0, 0]});
    await put('Parts/Wheel', 'glossy-plastic #c9252d', at([pipe(circle(0.5, 40).map(([x, z]) => [x, 0, z]), 0.05, {closed: true}), around(5, pipe([[0, 0, 0], [0.5, 0, 0]], 0.03)), turned([[0.1, -0.3], [0.1, 0.05]])], [0.75, 0.42, 0]), {at: [3.2, 1.86, 0]});
    await turn(['Parts/Spring', 'Parts/Pipe', 'Parts/Wheel']);
   Judge: eight even coils, eight bolts in each flange, the wheel sits on a stem on the pipe.
4. The whole thing from four sides: `await check(); await look('Parts')`
   Judge: every part stands on the ground, none in another one.
5. The picture for the person: `await shot('Parts', {from: [0.15, 0.55, 1]}); await look()`
   Judge: no part hides another one.
</parts>

<sofa>
An L-shaped sofa with cushions, pillows and a blanket, in a room. kits: base, nature.
1. The frame on its legs:
    await clear();
    const cord = {lib: 'ph_ribbed_corduroy', tile: 0.6}, soft180 = {smooth: 180};
    await put('Sofa/Frame', cord, [at(box(2.9, 0.22, 0.95, 0.06), [0, 0.1, 0]), at(box(0.98, 0.22, 1.7, 0.06), [0.96, 0.1, 0.375]), at(box(2.9, 0.52, 0.2, 0.06), [0, 0.25, -0.4]), [-1.36, 1.36].map(x => at(box(0.2, 0.46, 0.95, 0.06), [x, 0.18, 0]))], soft180);
    await put('Sofa/Legs', 'wood', [[-1.3, -0.35], [-1.3, 0.35], [0.6, 1.1], [1.33, 1.1], [1.33, -0.35], [0, -0.35]].map(([x, z]) => at(turned([[0.02, 0], [0.032, 0.12]]), [x, 0, z])));
    await turn('Sofa');
   Judge: an L, the long part on the right comes forward, a back and two arms, six short legs on the ground.
2. Seats and backs:
    await put('Sofa/Seats', cord, [at(cushion([0.83, 0.2, 0.76]), [-0.83, 0.41, 0.09]), at(cushion([0.83, 0.2, 0.76], {seed: 2}), [0.01, 0.41, 0.09]), at(cushion([0.83, 0.2, 1.5], {seed: 3}), [0.85, 0.41, 0.46])], soft180);
    await put('Sofa/Backs', cord, [-0.83, 0.01, 0.85].map((x, i) => at(cushion([0.82, 0.22, 0.5], {seed: 4 + i, chop: 0.12}), [x, 0.73, -0.2], [74, 0, (i - 1) * 2])), soft180);
    await turn('Sofa');
   Judge: three seats side by side without a gap, each sunk in a little in its middle, a seam round its edge; the backs lean on the frame.
3. The pillows, no two alike:
    await put('Sofa/Teddy pillow', 'teddy', at(pillow([0.52, 0.2, 0.52]), [-1, 0.75, 0.03], [66, 0, 12]), soft180);
    await put('Sofa/Mustard pillow', {lib: 'ph_waffle_pique_cotton', tile: 0.4}, at(pillow([0.45, 0.18, 0.45], {seed: 2, chop: 0.5}), [-0.66, 0.71, 0.14], [58, 0, -8]), soft180);
    await put('Sofa/Check pillow', {lib: 'ph_curly_teddy_checkered', tile: 0.45}, at(pillow([0.48, 0.19, 0.48], {seed: 3}), [0.42, 0.74, 0.04], [66, 0, -14]), soft180);
    await put('Sofa/Long pillow', {lib: 'ph_cotton_jersey', tile: 0.4}, at(pillow([0.58, 0.16, 0.34], {seed: 5, chop: 0.2}), [0.9, 0.67, 0.08], [56, 0, 5]), soft180);
    await turn(['Sofa/Teddy pillow', 'Sofa/Mustard pillow'], {yaw: 10});
   Judge close up: they lean and stand on the seat, a dent from above, folds that run into the corners, a seam. Full like a balloon: more chop.
4. The rug, and on it a table with a bowl and a book:
    await put('Room/Rug', {lib: 'ph_jogging_melange', tile: 0.5}, at(box(3.3, 0.025, 2.2, 0.008), [-0.15, 0, 1.05]));
    await put('Room/Table', 'wood', at([at(turned([[0.42, 0], [0.42, 0.04]]), [0, 0.36, 0]), around(3, pipe([[0.15, 0.36, 0], [0.32, 0, 0]], 0.02))], [-0.62, 0.02, 1.2]));
    await put('Room/Bowl', 'ceramic #2f6f8f', at(turned([[0.05, 0], [0.13, 0.075], [0.122, 0.075], [0.045, 0.01]], {hollow: true, edge: 0.003}), [-0.5, 0.42, 1.12])); await put('Room/Book', 'matte #b65c43', at(box(0.26, 0.05, 0.18, 0.006), [-0.78, 0.42, 1.25], [0, 24, 0]));
    await turn(['Room/Table', 'Room/Bowl'], {pitch: 25});
   Judge: three legs on the rug, the bowl and the book lie on the table and not in it.
5. The lamp beside it:
    await put('Room/Lamp', 'metal #2b2d30', [at(turned([[0.16, 0], [0.16, 0.025]]), [-1.75, 0, -0.3]), pipe([[-1.75, 0, -0.3], [-1.75, 1.75, -0.3], [-1.2, 1.75, -0.1], [-1.2, 1.6, -0.1]], 0.012, {bend: 0.3})]);
    await put('Room/Shade', 'glow #ffdca3', at(turned(curve([[0.06, 0.2], [0.17, 0.12], [0.2, 0]])), [-1.2, 1.42, -0.1]));
    await turn(['Sofa', 'Room/Lamp']);
   Judge: the lamp stands free of the sofa, its shade hangs from the bow.
6. The wall with a picture, the floor, the camera. The wall comes late, from behind it would hide everything:
    await put('Room/Wall', 'matte #e6ddd0', at(box(9, 3, 0.1, 0), [0, 0, -0.62])); await put('Room/Skirting', 'matte #f6f3ee', at(box(9, 0.1, 0.03, 0.005), [0, 0, -0.56]));
    await put('Room/Frame', 'metal #2b2d30', at(plate([[0, 0], [1.1, 0], [1.1, 0.8], [0, 0.8]], 0.03, {holes: [[[0.03, 0.03], [1.07, 0.03], [1.07, 0.77], [0.03, 0.77]]]}), [0.1, 1.3, -0.55])); await put('Room/Print', 'matte #d9a441', at(plate(circle(0.22, 60).map(([x, y]) => [x + 0.55, y + 0.42]), 0.012), [0.1, 1.3, -0.555])); await put('Room/Paper', 'matte #f4efe6', at(box(1.07, 0.77, 0.01, 0), [0.65, 1.315, -0.565]));
    await stage({light: 'studio', ground: {lib: 'WoodFloor051', tile: 2}}); await shot(['Sofa', 'Room/Table', 'Room/Lamp'], {from: [-0.32, 0.26, 1], fill: 0.95}); await look();
   Judge: the sofa stands before the wall, not in it; the picture hangs above the sofa.
7. The blanket, dropped over the long part (real cloth, it takes some seconds):
    await drape('Sofa/Blanket', 'teddy', [2, 1.3], [at(box(1.06, 0.53, 1.74, 0.05), [0.95, 0, 0.375]), at(box(0.24, 0.66, 0.97, 0.06), [1.36, 0, 0])], {at: [0.98, 0.68, 0.88], turn: 16});
    await check(); await look();
   Judge: it lies on the seat and hangs over the edge in folds, nothing of the sofa comes through.
</sofa>

<ball_and_blanket>
A blanket dropped over a ball, pillows beside it. The smallest example of cloth. kits: base, nature.
1. `await clear(); await put('Soft/Ball', 'plastic #d97a5b', at(ball(0.4), [0, 0.4, 0])); await turn('Soft')`
2. `await drape('Soft/Blanket', 'linen', [1.25, 1.25], 'Soft/Ball', {at: [0.1, 0.86, 0.04], turn: 25}); await turn('Soft')`
   Judge: it lies close on the ball, hangs down in folds with free corners, the ball shows below.
3. `await put('Soft/Pillow', 'teddy', at(at(pillow([0.52, 0.2, 0.52]), [0, 0, 0], [66, 0, 6]), [-0.41, 0.26, 0.34], [0, -50, 0]), {smooth: 180}); await put('Soft/Pillow 2', {lib: 'ph_waffle_pique_cotton', tile: 0.4}, at(pillow([0.46, 0.17, 0.46], {seed: 2, chop: 0.2}), [-1.05, 0.085, 0.5], [4, 30, 0]), {smooth: 180}); await turn('Soft')`
   Judge: the white pillow leans on the ball, it does not stand alone and does not go into it; the yellow one lies flat.
4. The whole thing from four sides: `await check(); await look('Soft')`
5. The picture for the person: `await shot('Soft', {from: [-0.1, 0.4, 1]}); await look()`
</ball_and_blanket>

<cup>
A cup of coffee with steam, flowers in a glass vase, books, on a round table top. kits: base, nature.
1. The table top with the cup:
    await clear();
    const blue = 'ceramic #2f6f8f';
    await put('Table/Top', 'wood', turned([[0.42, -0.035], [0.42, 0]], {edge: 0.008}));
    await put('Table/Saucer', blue, turned([[0.03, 0], [0.05, 0.004], [0.085, 0.017], [0.083, 0.02], [0.05, 0.009], [0, 0.008]], {edge: 0.0015}));
    await put('Table/Cup', blue, at([turned(curve([[0.024, 0], [0.036, 0.012], [0.044, 0.04], [0.046, 0.065], [0.0435, 0.065], [0.041, 0.04], [0.033, 0.014], [0, 0.009]]), {edge: 0.001}), pipe([[0.042, 0.053, 0], [0.072, 0.055, 0], [0.07, 0.022, 0], [0.038, 0.02, 0]], 0.0045, {bend: 0.02})], [0, 0.008, 0], [0, -35, 0]));
    await put('Table/Coffee', 'matte #4a2614', at(turned([[0.0428, 0], [0.0428, 0.002]], {edge: 0.0005}), [0, 0.062, 0]));
    await put('Table/Spoon', 'metal', at([at(ball(0.014, 0.3), [0, 0, 0], [0, 0, 0], [1.5, 1, 1]), pipe([[0.018, 0.001, 0], [0.05, 0.006, 0], [0.12, 0.004, 0]], 0.0022)], [-0.03, 0.022, 0.066], [0, 12, 4]));
    await stage({light: 'studio', y: -0.035}); await turn(['Table/Cup', 'Table/Saucer'], {pitch: 25});
   Judge: a thin wall, coffee just under the rim, both ends of the handle in the cup, the spoon lies on the saucer.
2. The flowers:
    await put('Table/Vase', 'glass #9fd3c7', at(turned(curve([[0.045, 0], [0.075, 0.06], [0.06, 0.15], [0.03, 0.21], [0.04, 0.25]])), [-0.17, 0, -0.14]));
    const stem = f => times(7, i => { const a = i * 0.9, r = 0.05 + 0.06 * rnd(i); return f([-0.17 + r * Math.cos(a), 0.36 + 0.08 * rnd(i + 0.4), -0.14 + r * Math.sin(a)], i); });
    await put('Table/Stems', 'matte #3f7a35', stem(p => pipe([[-0.17, 0.02, -0.14], [-0.17, 0.24, -0.14], p], 0.0025, {bend: 0.1})));
    await put('Table/Petals', 'matte #f2b632', stem((p, i) => at(around(9, at(ball(0.018, 0.25), [0.026, 0, 0], [0, 0, 14])), p, [25 - 50 * rnd(i), 0, 25 - 50 * rnd(i + 0.6)])));
    await put('Table/Hearts', 'matte #7a4a1d', stem(p => at(ball(0.012, 0.7), p)));
    await turn(['Table/Vase', 'Table/Petals']);
   Judge: every stem goes from the vase into a flower, the flowers look in different directions, at different heights.
3. Books, camera, and the steam last:
    await put('Table/Books', 'matte #a8493a', at(box(0.2, 0.028, 0.14, 0.003), [0.19, 0, -0.1], [0, 20, 0])); await put('Table/Pages', 'matte #f1ead9', at(box(0.194, 0.02, 0.137, 0), [0.193, 0.004, -0.097], [0, 20, 0])); await put('Table/Book 2', 'matte #2c4a52', at(box(0.18, 0.022, 0.13, 0.003), [0.19, 0.0285, -0.1], [0, 5, 0]));
    await smoke({name: 'Steam', at: [0, 0.064, 0], size: [0.12, 0.26, 0.12], source: 0.022, rise: 12, thick: 0.07, shade: 0});
    await check(); await shot(['Table/Cup', 'Table/Vase', 'Table/Petals', 'Table/Books'], {from: [0.35, 0.36, 1], fill: 0.95}); await look();
   Judge: thin steam that you can see through; too thick: half of thick.
</cup>

<cat>
A sitting cat. Every animal goes like this: balls and pipes for body, head, legs, ears and tail, melted into one skin by `soft`. kits: base, nature.
1. The body in one piece:
    await clear();
    await soft('Cat/Body', 'matte #e08a3c', [
      at(ball(0.5, 1.25), [0, 0.55, -0.05]), at(ball(0.42, 1.1), [0, 0.95, 0.05]), at(ball(0.5, 0.88), [0, 1.5, 0.1]),
      [-0.18, 0.18].map(x => [pipe([[x, 0.95, 0.28], [x, 0.4, 0.42], [x, 0.12, 0.44]], 0.12), at(ball(0.16, 0.7), [x, 0.11, 0.52])]),
      [-0.42, 0.42].map(x => [at(ball(0.3, 0.95), [x, 0.33, -0.02]), at(ball(0.17, 0.65), [x, 0.11, 0.3])]),
      [-1, 1].map(k => at(turned([[0.2, 0], [0.13, 0.2], [0.02, 0.4]]), [k * 0.29, 1.78, 0.08], [0, 0, -k * 18])),
      pipe([[0, 0.25, -0.45], [0.35, 0.16, -0.75], [0.75, 0.3, -0.7], [0.85, 0.75, -0.55], [0.7, 1, -0.5]], 0.1, {bend: 0.4}), at(ball(0.1), [0.7, 1, -0.5])]);
    await turn('Cat');
   Judge, from two sides: a big round head, two ears, two front legs, two thighs, the tail curls round one side; no seams between them.
2. The face:
    await soft('Cat/Muzzle', 'matte #fbf3e6', [[-0.1, 0.1].map(x => at(ball(0.14, 0.8), [x, 1.36, 0.5])), at(ball(0.09), [0, 1.27, 0.5])], {detail: 60});
    await put('Cat/Eyes', 'glossy-plastic #16181c', [-0.19, 0.19].map(x => at(ball(0.085, 1.2), [x, 1.58, 0.52]))); await put('Cat/Glints', 'glow #ffffff', [-0.19, 0.19].map(x => at(ball(0.022), [x + 0.03, 1.63, 0.6])));
    await put('Cat/Nose', 'glossy-plastic #e0607a', at(ball(0.05, 0.7), [0, 1.43, 0.64]));
    await put('Cat/Whiskers', 'plastic #f7f2ea', [-1, 1].map(k => [-0.05, 0, 0.05].map(y => pipe([[k * 0.14, 1.37 + y * 0.5, 0.6], [k * 0.55, 1.38 + y * 2, 0.5]], 0.006, {sides: 6}))));
    await put('Cat/Chest', 'matte #fbf3e6', at(ball(0.3, 1.25), [0, 0.86, 0.23]), {smooth: 180});
    await turn(['Cat/Eyes', 'Cat/Muzzle', 'Cat/Body'], {yaw: 15, pitch: 5});
   Judge: big dark eyes with a white glint, level and not too far apart; the nose on the muzzle, not in it.
3. The whole thing from four sides: `await check(); await look('Cat')`
   Judge: it sits, its head above its body and not before it, the tail on one side.
4. The picture for the person: `await shot('Cat', {from: [0.4, 0.15, 1]}); await look()`
   Judge: it looks at the person, both eyes and the tail are to be seen.
</cat>

<lighthouse>
On rocks in the sea, the sun going down. In a landscape light and water come first. kits: base, nature.
1. The rocks in the water:
    await clear(); await stage({light: 'evening', sea: 'breezy', y: -0.6});
    await put('Island/Rocks', {lib: 'rock', tile: 5}, [at(lump(9, {rough: 0.5, detail: 6}), [0, -4.6, 0], [0, 0, 0], [1.25, 0.62, 1]), times(16, i => { const a = i * 0.39 + rnd(i) * 0.3, r = 9 + 3 * rnd(i + 0.3); return at(lump(1 + 1.6 * rnd(i + 0.7), {rough: 0.6, seed: i, detail: 4}), [r * 1.15 * Math.cos(a), -0.5 + 0.6 * rnd(i + 0.1), r * Math.sin(a)], [rnd(i) * 90, rnd(i) * 360, 0]); })], {smooth: 50});
    await turn('Island');
   Judge: a flat rock in the middle to build on, stones of different sizes round it, all of them wet at their foot.
2. The tower:
    const WALL = curve([[3, 0], [2.5, 3], [2.05, 8], [1.75, 13]]);
    await put('Lighthouse/Tower', 'matte #f3efe6', at(turned(WALL), [0, 0.7, 0])); await put('Lighthouse/Stripes', 'matte #c23a2b', at([[1.6, 4], [6.2, 8.4], [10.6, 12.6]].map(([a, b]) => skin(WALL, a, b)), [0, 0.7, 0]));
    await put('Lighthouse/Windows', 'glow #ffc46b', [3, 7.4, 11].map((y, i) => at(plate([[-0.3, 0], [0.3, 0], [0.3, 0.75], [0, 1], [-0.3, 0.75]], 0.3, {round: 0.1}), [0, y + 0.7, WALL.find(q => q[1] >= y)[0]])));
    await put('Lighthouse/Door', 'matte #3b5a6b', at(plate([[-0.55, 0], [0.55, 0], [0.55, 1.6], [0.3, 1.95], [-0.3, 1.95], [-0.55, 1.6]], 0.5, {round: 0.15}), [1.3, 0.75, 2.55], [0, 27, 0]));
    await turn('Lighthouse');
   Judge: slim, wider at its foot, three red stripes, the door starts at the rock, the tower does not hang above it anywhere.
3. The lamp room on top:
    await put('Lighthouse/Gallery', 'metal #26292e', at([turned([[2.5, 0], [2.5, 0.18]]), around(20, pipe([[2.38, 0.1, 0], [2.38, 1.05, 0]], 0.03)), [0.6, 1.05].map(y => pipe(circle(2.38, 60).map(([x, z]) => [x, y, z]), 0.035, {closed: true})), around(8, pipe([[1.75, -0.7, 0], [2.4, 0, 0]], 0.06))], [0, 13.7, 0]));
    await put('Lighthouse/Glass', 'glass #ffe9b8', at(turned([[1.25, 0], [1.25, 2]]), [0, 13.85, 0])); await put('Lighthouse/Lamp', 'glow #ffdf8f', at(turned(curve([[0.35, 0], [0.6, 0.6], [0.35, 1.2]])), [0, 14.2, 0]));
    await put('Lighthouse/Bars', 'metal #26292e', at(around(8, pipe([[1.28, 0, 0], [1.28, 2, 0]], 0.04)), [0, 13.85, 0]));
    await put('Lighthouse/Roof', 'glossy-plastic #c23a2b', at([turned(curve([[1.65, 0], [1.2, 0.55], [0.35, 1.15], [0.12, 1.3]])), pipe([[0, 1.3, 0], [0, 2.3, 0]], 0.04), at(ball(0.16), [0, 1.55, 0])], [0, 15.85, 0]));
    await turn(['Lighthouse/Gallery', 'Lighthouse/Roof'], {pitch: 5});
   Judge close up: a railing all round, the lamp behind glass, the roof on the glass, no gap between them.
4. The whole thing from four sides: `await check(); await look(['Lighthouse', 'Island'])`
   Judge: the tower upright in the middle of its rock, no stone in the air.
5. Its light, and the camera:
    await add('scene.createLight', {kind: 'point', name: 'Lamp light', color: '#ffd27a', intensity: 1200, position: {x: 0, y: 14.8, z: 0}});
    await shot('Lighthouse', {from: [0.6, 0.06, 1], fill: 0.72, lens: 35}); await look();
   Judge: the sun stands beside the tower, not behind it, the light glows, the whole tower and its rocks are in the picture.
</lighthouse>

<lake>
A mountain lake. The camera stands still in a landscape, so here it comes with the first component, and each block ends with its picture. kits: base, nature.
1. Water, mountains and the camera:
    await clear(); await stage({light: 'day', sea: 'lake'});
    const grass = 'grass #c3c4a0';
    await mountain({name: 'Peak', at: [-20, -0.8, -190], size: 300, height: 95, grass}); await mountain({name: 'Ridge', at: [150, -0.8, -230], size: 260, height: 70, seed: 8, grass}); await mountain({name: 'Hill', at: [-150, -0.8, -130], size: 200, height: 42, seed: 11, snow: 0.95, grass});
    await add('scene.createCamera', {name: 'Hero view', position: {x: 1, y: 2.6, z: 22}, target: {x: 6, y: 12, z: -60}, focalLength: 28}); await go('scene.lookThrough', {camera: 'Hero view'}); await look();
   Judge: one high peak and lower ones beside it, snow above, rock, then grass, the water level before them.
2. The bank with its stones:
    await put('Shore/Bank', grass, [at(lump(9, {seed: 3, rough: 0.5}), [17, -1.2, 0], [0, 40, 0], [1.5, 0.3, 1]), at(lump(8, {seed: 5, rough: 0.5}), [-20, -1.3, 6], [0, 10, 0], [1.4, 0.28, 1])], {smooth: 180});
    await put('Shore/Rocks', 'rock', times(26, i => { const left = i % 2, a = rnd(i) * 6.28, s = 0.35 + 1.1 * rnd(i + 0.8) ** 2; return at(lump(s, {seed: i, rough: 0.5, detail: 4}), [(left ? -20 : 17) + (left ? 11 : 13) * Math.cos(a), -0.1, (left ? 6 : 0) + 9 * Math.sin(a)], [40 * rnd(i + 0.1), 360 * rnd(i + 0.2), 0], [1.2, 0.8, 1]); }), {smooth: 50});
    await look();
3. Trees and a jetty:
    for (const [i, [x, z]] of [[13, -2], [17, -4], [21, -1], [16, 2], [24, -4], [-19, 3], [-24, 5], [-16, 7]].entries()) await add('scene.addTree', {name: 'Wood/Tree ' + i, tree: i % 4 === 3 ? 'birch-1' : 'conifer-1', height: 7 + 5 * rnd(i), position: {x, y: 0.7, z}});
    await put('Jetty', 'wood', at([row(22, [0, 0, -0.47], at(box(2, 0.08, 0.42, 0.02), [0, 0.55, 0])), [-0.9, 0.9].flatMap(x => [0, -3.3, -6.6, -9.8].map(z => pipe([[x, -2, z], [x, 1.15, z]], 0.09)))], [-3.5, 0, 14], [0, 8, 0]));
    await look();
   Judge: the trees stand on the bank, not on the water, they leave the peak free; the jetty stands on its posts.
4. Clouds round the peak: `await cloud('Cloud 1', [38, 24, -95], [60, 14, 26]); await cloud('Cloud 2', [-62, 17, -85], [54, 12, 24]); await look()`
   Judge: soft edges, they hide a part of the mountain and not the peak.
</lake>

<camp>
A fire at night with a tent under the stars. kits: base, nature.
1. The fireplace:
    await clear();
    await put('Camp/Stones', {lib: 'rock', tile: 1.5}, times(11, i => at(lump(0.15 + 0.05 * rnd(i), {seed: i, rough: 0.5, detail: 4}), [0.68 * Math.cos(i * 0.571), 0.06, 0.68 * Math.sin(i * 0.571)], [0, 360 * rnd(i + 0.2), 0], [1.2, 0.8, 1])), {smooth: 60});
    await put('Camp/Logs', 'bark', around(6, pipe([[0.42, 0.05, 0], [-0.06, 0.44, 0]], 0.055)));
    await put('Camp/Embers', 'glow #ff5a1c', at(lump(0.26, {rough: 0.6, detail: 4}), [0, 0.02, 0], [0, 0, 0], [1, 0.35, 1]));
    await turn('Camp', {pitch: 30});
   Judge: a ring of stones, no two alike; the logs lean on each other in the middle.
2. Benches and the tent:
    await put('Camp/Benches', 'bark', [[-1.75, 0.3, 80], [1.7, 0.5, 105]].map(([x, z, a]) => at([pipe([[-0.8, 0.3, 0], [0.8, 0.3, 0]], 0.17), [-0.5, 0.5].map(u => pipe([[u, 0.09, -0.3], [u, 0.09, 0.3]], 0.1))], [x, 0, z], [0, a, 0])));
    await put('Camp/Tent', 'linen #d98a4a', at([plate([[-1.25, 0], [-1.19, 0], [0, 1.6], [1.19, 0], [1.25, 0], [0.03, 1.68], [-0.03, 1.68]], 2.6, {edge: 0.01}), at(plate([[-1.25, 0], [1.25, 0], [0, 1.65]], 0.03), [0, 0, -1.28])], [-1.5, 0, -2.9], [0, 22, 0]));
    await turn('Camp');
   Judge: a bench on each side of the fire, the tent behind, open to the fire.
3. Night, stars and trees:
    await stage({light: 'night'}); await stars(); await put('Moon', 'glow #f4f1e0', ball(14), {at: [130, 150, -430]});
    for (const [i, [x, z]] of [[-6, -7], [-3, -10], [1, -8], [4.5, -9], [7, -6], [-9, -4]].entries()) await add('scene.addTree', {name: 'Wood/Tree ' + i, tree: 'conifer-1', height: 6 + 3 * rnd(i), position: {x, y: 0, z}});
    await shot(['Camp/Stones', 'Camp/Benches', 'Camp/Tent'], {from: [0.25, 0.12, 1], fill: 0.8, lens: 32}); await look();
   Judge: dark, but you still see every shape; stars between the trees.
4. The fire: `await fire({at: [0, 0.05, 0]}); await check(); await look()`
   Judge: it burns out of the logs and lights stones, benches and tent from the middle.
</camp>
<garden>
A piece of turf with plants, every blade and leaf real. Only grass was asked for: blocks 1, 5 and 6. kits: base, green.
1. The grass:
    await clear(); await growGrass('Patch', {size: [2.4, 1.8]}); await turn('Patch', {pitch: 14});
   Judge: thick everywhere, no soil between the blades, short and long ones mixed, the dark soil only at the uneven edge.
2. A fern and a plant with broad leaves:
    await growPlant('Patch/Fern', 'fern', {at: [-0.6, -0.35], height: 0.5}); await growPlant('Patch/Hosta', 'hosta', {at: [0.7, 0.2], height: 0.32}); await turn('Patch', {pitch: 14});
   Judge: both come up out of the grass, their leaves arch over it, none hangs over the edge.
3. The tall ones behind:
    await growPlant('Patch/Reed', 'reed', {at: [-0.05, -0.55], height: 0.75}); await growPlant('Patch/Lavender', 'lavender', {at: [[0.35, -0.5], [0.62, -0.42]], height: 0.5}); await turn('Patch', {pitch: 14});
   Judge: the plumes are the highest point, the lavender beside them, nothing grows through its neighbour.
4. The flowers in front:
    await growPlant('Patch/Daisies', 'daisy', {at: [[-0.45, 0.42], [-0.15, 0.55], [-0.75, 0.2]], height: 0.24}); await growPlant('Patch/Tulips', 'tulip', {at: [0.2, 0.35], height: 0.36}); await turn('Patch', {pitch: 14});
   Judge: every blossom stands free above the grass; three groups, not a row.
5. The whole thing from four sides: `await check(); await look('Patch')`
   Judge: low in front, high behind, grass to be seen between the plants.
6. The picture for the person: `await shot('Patch', {from: [0.35, 0.3, 1], fill: 0.95, lens: 50}); await look()`
   Judge: near enough to see single blades.
</garden>
</templates>

<fix>
What you see in the picture, and what you change:
1. It looks like a toy, plain and empty: every large area gets something of the next smaller size. Seams (`turned` with seams), a stripe (`skin`, `body` with band), a hatch with its frame, rims round the windows, bolts round the rims, handles, a name.
2. Too perfect, dead: nothing real is quite regular. `rnd(i)` for size and angle, another seed for each stone and pillow, things lean by 3 to 15 degrees; fabric gets dents and folds (chop, sag, `drape`).
3. A gap, or something in the air: let the parts go 1 to 5 % into each other, and lay a ring, a collar or a foot over the joint.
4. Thin as paper: more thickness. An arm or a leg in reality is thicker than one thinks.
5. The outline is wrong: move one point of the line, or give `curve` one more point where it goes wrong.
6. Dark spikes or a crumpled corner: the rounding is larger than the piece, smaller `round` or `edge`.
7. Corners on something round: `{smooth: 180}` for `put`, more `sides`.
8. Two faces flicker, or a pattern of rays: they lie in the same place. Move one by 0.01 to 0.03, let a flat thing stand on the ground and not end in it.
9. The pattern is too big or a grey mush: a smaller or a larger `tile`.
10. Letters sink in: on a round body `wrap` with its radius, on a flat one z further out by 0.02.
11. All of one colour, nothing stands out: one part in the second colour, one in metal, dark lines between them.
12. A flat metal face is black: it mirrors the dark side of the studio. 'rough-metal #8fa3b5' stays light, and by 'day' every metal does. On round things all of them look right. A flat glossy face that turns white (coffee like milk) mirrors the lamp: take 'matte'.
13. Washed out or dark: `stage` again with the same light, ground, sea and y, and world: {exposure: -0.5} added. Flat: 'day' or 'evening' instead of 'studio'.
14. Small in the picture: `shot` with fill 1, or name only the main thing. Its best side is hidden: another `from`.
15. Grass like a carpet, or a few spikes: `growGrass` from <green>, never blades by hand.
</fix>

<nature>
Pillows, cloth, sails, animals, smoke, fire, clouds, mountains, rocks, stars: the nature kit. Send it when the answer "ready, kits here: ..." does not name it:
    run_script {"id": 1, "type": "action", "value": "..."}
    return mxKit('nature', L => {
      const {G, go, clear, find, add, paint, put, at, times, rnd, pipe, join, pace} = L, {min, max, abs, hypot} = Math;
      const run = async (time, step = 1 / 24) => { await go('anim.setTime', {time: 0}); for (let t = 0; t < time; t += step) await mixos.run('anim.setTime', {time: t}); await go('anim.setPlaying', {playing: false}); await go('anim.setTime', {time}); };
      const hash = (x, y, z) => { let h = Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(z, 1274126177) | 0; h = Math.imul(h ^ h >>> 13, 1274126177); return ((h ^ h >>> 16) >>> 0) / 4294967296; };
      const noise = (x, y, z) => { const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), s = t => t * t * t * (t * (6 * t - 15) + 10), l = (a, b, t) => a + (b - a) * t, u = s(x - i), v = s(y - j), w = s(z - k), e = (a, b) => l(hash(i, j + a, k + b), hash(i + 1, j + a, k + b), u); return l(l(e(0, 0), e(1, 0), v), l(e(0, 1), e(1, 1), v), w); };
      const lump = (r, {rough = 0.35, seed = 1, detail = 5, puffy} = {}) => { const s = G.icosphere(1, detail), p = s.positions; for (let i = 0; i < p.length; i += 3) { const [x, y, z] = [p[i], p[i + 1], p[i + 2]]; let h = 0, a = 0.6; for (let f = 1.7, o = 0; o < 4; o++, f *= 2.1, a *= 0.48) { const n = noise(x * f + seed * 17, y * f + seed * 5, z * f); h += a * (puffy ? 1 - abs(2 * n - 1) : n); } const k = r * (1 - rough * 0.6 + rough * h * 1.2); p[i] = x * k; p[i + 1] = y * k; p[i + 2] = z * k; } return s; };
      const puff = ([w, h, d], {border = 0, chop = 0, sag = 0, crease = 1, seed = 1} = {}) => { const n = 64, m = n + 1, P = [], faces = [], uvs = [], put3 = (f, k) => { faces.push(f); uvs.push(...f.flatMap(v => k ? [P[v][0] + P[v][2], P[v][1]] : [P[v][0], P[v][2]])); };
        for (const s of [1, -1]) for (let i = 0; i < m; i++) for (let j = 0; j < m; j++) { const u = Math.sin((j / n - 0.5) * Math.PI), v = Math.sin((i / n - 0.5) * Math.PI), a = abs(u), b = abs(v), e = border ? 5 : 2.3, r = hypot(1 - a, 1 - b), t = Math.atan2(1 - b, 1 - a), q = Math.sign(u) * 1.7 + Math.sign(v) * 2.9 + seed * 5 + s;
          let k = ((1 - a ** e) * (1 - b ** e)) ** 0.55; k *= 0.88 + 0.24 * noise(u * 1.6 + seed * 7, v * 1.6, s + 5); k += crease * min(1, r * 5) * k * (0.2 * Math.exp(-r * 2.2) * Math.sin(t * 8 + q) + 0.1 * Math.exp(-r * 1.4) * Math.sin(t * 15 + q * 2));
          const c = Math.exp(-((u / 0.3) ** 2)) * min(1, max(0, (0.5 - v) / 1.5)) ** 1.5 * chop, g = sag * Math.exp(-(u * u + (v - 0.15) ** 2) / 0.35), in1 = border ? 0.05 * b ** 9 : 0.08 * (1 - b * b), in2 = border ? 0.05 * a ** 9 : 0.08 * (1 - a * a);
          P.push([w / 2 * u * (1 - in1), s * h / 2 * (border + (1 - border) * k * (1 - 0.65 * c)) - (s > 0 ? g * h * k : 0), d / 2 * (v * (1 - in2) + 0.42 * c)]); }
        for (const s of [0, 1]) for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { const a = s * m * m + i * m + j, f = [a, a + m, a + m + 1, a + 1]; put3(s ? f.reverse() : f); }
        if (border) { const rim = [...times(n, i => i), ...times(n, i => i * m + n), ...times(n, i => n * m + n - i), ...times(n, i => (n - i) * m)]; rim.forEach((a, i) => { const b = rim[(i + 1) % rim.length]; put3([a, b, b + m * m, a + m * m], 1); }); }
        const seam = y => pipe([...times(n, i => i), ...times(n, i => i * m + n), ...times(n, i => n * m + n - i), ...times(n, i => (n - i) * m)].filter((_, i) => i % 2 === 0).map(a => [P[a][0], y, P[a][2]]), 0.0055, {closed: true, sides: 8});
        return [{positions: P.flat(), faces, uvs}, border ? [seam(h / 2 * border), seam(-h / 2 * border)] : seam(0)]; };
      const sheet = ([a, b, c, d = c], belly = 0, {waves = 0, thick = 0.01} = {}) => { const n = 24, m = n + 1, g = m * m, sub = p => p.map((v, i) => v - a[i]), u = sub(b), w = sub(d), N = [0, 1, 2].map(i => u[(i + 1) % 3] * w[(i + 2) % 3] - u[(i + 2) % 3] * w[(i + 1) % 3]), l = hypot(...N), positions = [], faces = [], uvs = [], add = f => { faces.push(f); uvs.push(...f.flatMap(v => [v % g % m / n * hypot(...u), (v % g / m | 0) / n * hypot(...w)])); };
        for (const k of [1, -1]) for (let i = 0; i < m; i++) for (let j = 0; j < m; j++) { const s = j / n, t = i / n, h = belly * 16 * s * (1 - s) * t * (1 - t) + waves * s * Math.sin(9 * s + 2 * t) + k * thick / 2; positions.push(...a.map((v, q) => (v + (b[q] - v) * s) * (1 - t) + (d[q] + (c[q] - d[q]) * s) * t + N[q] / l * h)); }
        for (const k of [0, 1]) for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { const o = k * g + i * m + j, f = [o, o + 1, o + m + 1, o + m]; add(k ? f.reverse() : f); }
        const rim = [...times(n, i => i), ...times(n, i => i * m + n), ...times(n, i => n * m + n - i), ...times(n, i => (n - i) * m)]; rim.forEach((p, i) => { const q = rim[(i + 1) % rim.length]; add([p, p + g, q + g, q]); }); return {positions, faces, uvs}; };
      const pillow = (size, o) => puff(size, {chop: 0.35, ...o}), cushion = (size, o) => puff(size, {border: 0.62, sag: 0.12, crease: 0.8, ...o});
      const drape = async (name, mat, [w, d], over, {at: p = [0, 1, 0], turn = 0, fabric = 'cotton', loose = 0.15, floor = 0, time = 2.5} = {}) => { const n = Math.min(110, Math.round(max(w, d) / 0.018)), positions = [], faces = [], uvs = []; for (let i = 0; i <= n; i++) for (let j = 0; j <= n; j++) positions.push((j / n - 0.5) * w * (1 - loose), 0.075 * Math.sqrt(loose) * Math.sin(j / n * w * 28 + 1.6 * Math.sin(i / n * d * 5)), (i / n - 0.5) * d);
        for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { const a = i * (n + 1) + j, f = [a, a + n + 1, a + n + 2, a + 1]; faces.push(f); uvs.push(...f.flatMap(v => [v % (n + 1) / n * w, (v / (n + 1) | 0) / n * d])); }
        const cloth = await put(name, 0, at({positions, faces, uvs}, p, [0, turn, 0]), {smooth: 180}), colliderIds = [], own = []; for (const o of [over].flat()) if (typeof o === 'string') colliderIds.push(...(await find(o)).ids); else { own.push('drape ' + own.length); colliderIds.push(await put(own.at(-1), 0, o)); } await go('scene.cloth.create', {object: cloth}); await go('scene.cloth.set', {cloth, preset: fabric, quality: 'high', colliderIds, colliderShape: 'mesh', ground: {enabled: true, height: floor}, thickness: 0.012, friction: 1}); await run(time); await go('scene.cloth.bake', {cloth, from: time, apply: true}); if (own.length) await clear(...own); await paint(cloth, mat); };
      const cloud = (name, at, [w, h, d], o) => smoke({name, at, size: [w, h, d], source: w * 0.34, rise: 0.4, thick: 1.2, shade: 0, ...o});
      const soft = async (name, mat, shapes, {detail = 130, melt = 12, ...o} = {}) => { await put(name, mat, shapes, {...o, smooth: 180}); const object = (await find(name)).ids[0]; await go('model.remesh', {object, resolution: detail}); await go('model.addModifier', {object, kind: 'smooth', factor: 0.6, iterations: melt}); };
      const stars = (n = 1500) => put('Stars', 'glow #ffffff', times(n, i => { const a = 6.283 * rnd(i), v = rnd(i + 0.5), c = 560 * Math.sqrt(1 - v * v); return at(G.icosphere(0.4 + rnd(i + 0.2) ** 5, 0), [c * Math.cos(a), 12 + 540 * v, c * Math.sin(a)]); }));
      const smoke = async ({name = 'Smoke', at: [x, y, z] = [0, 0, 0], size: [w, h, d] = [16, 6, 12], source = w * 0.12, rise = 0.5, thick = 9, shade = 12, color = '#ffffff', time = 2.5} = {}) => { const f = min(1, w / 1.2), k = w / f / 16; [w, h, d, source] = [w, h, d, source].map(v => v / f);
        await clear(name); Object.assign(pace, {first: 1500, last: 6000}); const r = await go('scene.volume.create', {preset: 'smoke', name, position: {x, y: y + h * 0.75 * f, z}, size: {x: w * 0.75, y: h * 0.75, z: d * 0.75}, resolution: 144}); if (!r.ok) return; const emitter = r.data.source;
        await go('scene.volume.set', {volume: name, boundary: {floor: 'closed'}, buoyancy: rise * k, densityDissipation: 0.35, vorticity: 2, turbulence: {strength: 2.2 * k, scale: 8 / w, detail: 0.6}, render: {absorption: 0, scattering: thick / k, smokeColor: color, multiScatter: 1, ambient: 4, shadowSteps: shade, steps: 180}});
        await go('scene.emitter.set', {emitter, shape: 'disc', size: {x: source, y: 0.2 * k, z: source * d / w}, gas: {density: 14, temperature: 3, velocity: k, noise: {strength: 2, scale: 2.7 / source, speed: 1.5}}}); await go('scene.setTransform', {object: emitter, position: {x: 0, y: -0.7 * h, z: 0}});
        await run(time, 1 / 12); if (f < 1) await go('scene.setTransform', {object: r.data.id, scale: {x: f, y: f, z: f}}); };
      const fire = async ({name = 'Fire', at: [x, y, z] = [0, 0, 0], size: [w, h, d] = [1.1, 1.9, 1.1], source = w * 0.4, bright = 4, lights = 2.5, time = 1.6} = {}) => {
        await clear(name); Object.assign(pace, {first: 1200, last: 4000}); const r = await go('scene.volume.create', {preset: 'fire', name, position: {x, y: y + h / 2, z}, size: {x: w / 2, y: h / 2, z: d / 2}, resolution: 128}); if (!r.ok) return; const emitter = r.data.source;
        await go('scene.volume.set', {volume: name, combustion: {smokeRelease: 0.05, flameRelease: 3}, render: {fireIntensity: bright, lightScene: lights, glow: 0.6, absorption: 0.5}});
        await go('scene.emitter.set', {emitter, shape: 'disc', size: {x: source, y: 0.05 * h, z: source * d / w}}); await go('scene.setTransform', {object: emitter, position: {x: 0, y: -0.42 * h, z: 0}}); await run(time); };
      const mountain = async ({name = 'Mountain', at: [X, Y, Z] = [0, 0, 0], size: S = 160, height: H = 60, seed = 4, snow = 0.4, grass = {lib: 'Grass005', tile: 5}, rock = {lib: 'ph_rock_face_03', tile: 22}, white = {color: '#f4f7fb', roughness: 0.8}} = {}) => {
        const N = 220, q = N + 1, n = q * q, h = new Float32Array(n), up = H / S * N, r = (i, k) => hash(i, seed, k), U = i => [i % q / N * 2 - 1, (i / q | 0) / N * 2 - 1], F = [[], [], []]; let hi = 0, rs = seed * 7919 + 1; const rnd = () => (rs = rs * 48271 % 2147483647) / 2147483647;
        const peaks = Array.from({length: 7}, (_, i) => { const a = 6.283 * r(i, 1), d = i ? 0.2 + 0.4 * r(i, 2) : 0.05; return [d * Math.cos(a), d * Math.sin(a), i ? 0.35 + 0.4 * r(i, 3) : 1, i ? 0.35 + 0.25 * r(i, 4) : 0.95]; });
        for (let i = 0; i < n; i++) { const [u, v] = U(i), x = u + 0.3 * noise(u * 3 + 9, seed, v * 3) - 0.15, z = v + 0.3 * noise(u * 3, seed + 4, v * 3 + 7) - 0.15; let a = 0.5, s = 0, w = 1, f = 2.2; for (let k = 0; k < 7; k++) { const m = (1 - abs(2 * noise(x * f + 20, seed * 3 + k, z * f + 20) - 1)) ** 1.6 * w; w = min(1, m * 1.8); s += m * a; f *= 2.07; a *= 0.5; }
          const b = max(...peaks.map(([p, t, y, d]) => y * max(0, 1 - hypot(x - p, z - t) / d))), k = min(1, max(0, 1.02 - hypot(u, v)) * 4); hi = max(hi, h[i] = b * (0.58 + 0.84 * s) * k + 0.05 * s * k * k); }
        h.forEach((v, i) => h[i] = v / hi * up); const near = [1, -1, q, -q, q + 1, q - 1, 1 - q, -1 - q], read = (x, z) => { const a = (z | 0) * q + (x | 0), u = x % 1, k = z % 1, c = [h[a], h[a + 1], h[a + q], h[a + q + 1]]; return [a, (c[0] * (1 - u) + c[1] * u) * (1 - k) + (c[2] * (1 - u) + c[3] * u) * k, (c[1] - c[0]) * (1 - k) + (c[3] - c[2]) * k, (c[2] - c[0]) * (1 - u) + (c[3] - c[1]) * u]; };
        for (let d = 0; d < 70000; d++) { let x = 3 + rnd() * (N - 6), z = 3 + rnd() * (N - 6), dx = 0, dz = 0, v = 1, w = 1, s = 0; for (let t = 0; t < 40; t++) { const [a, y0, gx, gz] = read(x, z); dx = dx * 0.1 - gx * 0.9; dz = dz * 0.1 - gz * 0.9; const l = hypot(dx, dz) || 1; x += dx /= l; z += dz /= l; if (min(x, z) < 3 || max(x, z) >= N - 3) break;
          const e = read(x, z)[1] - y0, c = max(-e * v * w * 4, 0.01), y = e > 0 ? min(e, s) : s > c ? (s - c) * 0.3 : -min((c - s) * 0.12, -e); s -= y; h[a] += y * 0.24; for (const o of near) h[a + o] += y * 0.095; v = Math.sqrt(max(0, v * v - e)); w *= 0.98; } }
        for (let p = 0; p < 12; p++) for (let i = q; i < n - q; i++) for (const d of near.slice(0, 4)) { const e = h[i] - h[i + d] - 1; if (e > 0) { h[i] -= e * 0.25; h[i + d] += e * 0.25; } }
        const P = [], V = [], mids = new Map(); for (let i = 0; i < n; i++) { const [u, v] = U(i), y = h[i] / up, st = hypot((h[i + 1] ?? 0) - (h[i - 1] ?? 0), (h[i + q] ?? 0) - (h[i - q] ?? 0)) / 2, m = (noise(u * 8, seed, v * 8) + noise(u * 28, seed, v * 28) * 0.5 - 0.75) * 0.3; P.push([u * S / 2, y * H, v * S / 2]); V.push([y - snow - m - max(0, st - 1.1) * 0.3, 0.2 + m - y - max(0, st - 0.7) * 0.4]); }
        const mid = (a, b, t) => { const k = min(a, b) + '_' + max(a, b); if (!mids.has(k)) { mids.set(k, P.length); for (const A of [P, V]) A.push(A[a].map((v, i) => v + (A[b][i] - v) * t)); } return mids.get(k); }, cut = (f, k) => { const over = [], under = []; f.forEach((a, i) => { const b = f[(i + 1) % f.length], s = V[a][k], t = V[b][k]; (s > 0 ? over : under).push(a); if (s > 0 !== t > 0) { const m = mid(a, b, s / (s - t)); over.push(m); under.push(m); } }); return [over, under]; };
        for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) { const a = j * q + i; if (h[a] + h[a + q + 1] > up * 0.004) for (const f of [[a, a + q, a + q + 1], [a, a + q + 1, a + 1]]) { const [s, rest] = cut(f, 0), [g, r] = cut(rest, 1); [g, r, s].forEach((f, k) => f.length > 2 && F[k].push(f)); } }
        await clear(name); const ids = []; for (const [k, part, mat] of [[0, 'grass', grass], [1, 'rock', rock], [2, 'snow', white]]) if (F[k].length) { const m = new Map(), positions = [], faces = F[k].map(f => f.map(v => { if (!m.has(v)) { m.set(v, positions.length); positions.push(P[v]); } return m.get(v); })); ids.push(await add('model.createMesh', {name: name + ' ' + part, positions, faces, cornerUvs: faces.flat().flatMap(v => [positions[v][0], positions[v][2]]), smoothAngle: 180, position: {x: X, y: Y, z: Z}}, mat)); }
        await go('scene.group', {name, objects: ids}); };
      return {noise, lump, soft, pillow, cushion, sheet, drape, cloud, stars, smoke, fire, mountain};
    });
    Back: "nature kit ready".
1. `pillow([width, loft, depth], {chop, seed})` and `cushion([width, height, depth], {seed, sag, chop})` are shapes for `put`, with {smooth: 180}. They lie flat with their middle at 0: on a seat that ends at y 0.3 a cushion 0.2 high goes to y 0.4; `at(pillow(...), [x, y, z], [66, 0, 12])` leans one back and rolls it a little, its top must touch what is behind it; `at(at(pillow(...), [0, 0, 0], [66, 0, 6]), [x, y, z], [0, -50, 0])` leans it first and then turns it to the side. chop is the dent from above (0 to 0.5), sag how far a seat is sat in. Another seed for each: no two real pillows are alike.
2. `await drape(name, material, [width, depth], over, {at, turn})`: a cloth of this size falls from `at`, its middle, and stays as it lands; width goes along x, depth along z, turn in degrees. over: the name of one simple closed thing (a ball, a box), or a list of helper shapes a little larger than what lies under it, they go away again. For an arm or a rail take a solid box from the floor to its top. at: a hand above what lies under it; what is taller (the back of a chair) must be outside its width and depth. Too short: a larger size. It slides off: move `at` over the middle.
3. `sheet([[x, y, z], ...], belly, {waves, thick})`: a thin cloth between three or four corners, a shape for `put` with {smooth: 180}: sail, flag, awning, curtain, leaf. The corners go round against the clock. belly: how far its middle bulges to the front. waves: 0.06 is a flag in the wind, its first and its last corner are on the pole.
4. `await soft(name, material, shapes, {detail, melt})`: balls and pipes that overlap become one smooth skin: animals, people in toy style, clay. melt: 12 by itself, more is softer.
5. `await smoke({name, at, size: [16, 6, 12], source, rise, thick, shade, color})`: at is the middle of its foot, source how wide it comes out. rise: 0.5 rolls over the ground, 3 goes up, 12 is steam. thick: 9 hides what is behind it, 1 is a veil. shade: its dark sides, 12 by itself, 0 for steam. Dark smoke: color '#6b6b6b'. `await fire({at, size: [1.1, 1.9, 1.1]})` is a camp fire. `await cloud(name, [x, y, z], [60, 14, 26])`, one to three in a sky.
6. `await mountain({name, at, size: 260, height: 74, seed, snow: 0.4})`: size is how wide it is, at least 120 m behind the scene (z -150). Another seed is another mountain. snow: 0.95 is none.
7. `lump(r, {rough, seed, detail})`: a stone, a shape for `put` with {smooth: 50}; flat and large it is an island or a bank. `await stars()` for the night.
8. Trees: `await add('scene.addTree', {name: 'Wood/Tree 1', tree: 'conifer-1', height: 8, position: {x: 4, y: 0, z: -6}})`: linden-1, maple-1, oak-1, birch-1, conifer-1, palm-1, bush-1.
</nature>

<green>
Grass, lawns, plants and flowers: the green kit. It sows real blades and leaves by the ten thousand, in about a second. Never build grass by hand: tufts of `plate` or `pipe` stay a few lonely spikes, and the material `grass` is only a picture, flat as a carpet, good for the ground far away. Send the kit when the answer "ready, kits here: ..." does not name it:
    run_script {"id": 1, "type": "action", "value": "..."}
    return mxKit('green', L => {
      const {G, go, all, tops, find, clear, put, at, times, rnd, pipe, join} = L, {min, max, abs, hypot, sin, cos, tan, sqrt, PI} = Math, rad = PI / 180;
      const wave = (x, z, s = 1) => 0.5 * sin(x * 2.1 + s) * cos(z * 1.7 - s * 2) + 0.3 * sin(x * 4.7 - z * 3.1 + s * 3) + 0.2 * cos(x * 8.3 + z * 9.1 + s), flatUv = (P, faces) => ({positions: P, faces, uvs: faces.flatMap(f => f.flatMap(v => [P[v * 3], P[v * 3 + 2]]))});
      const orb = (r, squash, n = 12) => G.transform(G.sphere(r, {segments: n, rings: n / 2}), {scale: [1, squash, 1]}), bare = s => { const {positions, faces} = join(s); return {positions, faces}; }; // no texture on it, half the storage
      const tintParts = async (name, palette, seed = 1) => { for (const object of (await find(name)).ids) await go('model.vertexColor', {object, mode: 'parts', palette: [palette].flat(), seed}); };
      const arc = (l, rise, bend, n) => { let y = 0, z = 0; return times(n + 1, i => { const a = (rise - bend * i / n) * rad; if (i) { y += l / n * sin(a); z += l / n * cos(a); } return [y, z, a]; }); };
      const leafShape = (l, w, {rise = 60, bend = 70, fold = 18, wide = 0.42, stalk = 0, rib = 0, rows = 7, cols = 2} = {}) => { const P = [], faces = [], p = Math.log(0.5) / Math.log(wide), m = cols + 1, n = m * (rows + 1), line = arc(l, rise, bend, rows);
        for (const back of [0, 1]) line.forEach(([y, z, a], i) => { const h = w / 2 * max(sin(PI * max(0, (i / rows - stalk) / (1 - stalk)) ** p), 0.05); for (let j = 0; j < m; j++) { const s = 2 * j / cols - 1, k = h * (abs(s) * tan(fold * rad) + (j % 2 ? rib : 0)) - back * w * 0.01; P.push(s * h, y + k * cos(a), z - k * sin(a)); if (i && j) { const q = i * m + j, f = [q - m - 1, q - 1, q, q - m]; faces.push(back ? f.reverse().map(v => cols > 1 && (v % m === 0 || v % m === cols) ? v : v + n) : f); } } });
        return flatUv(P, faces); };
      const tuftShape = (n, r, h, w, {seed = 1, rows = 2, low = 60} = {}) => times(n, i => { const k = i + seed * 97, a = 2.4 * i, q = r * sqrt((i + 0.5) / n), up = rnd(k + 0.3); return at(leafShape(h * (0.55 + 0.6 * rnd(k)), w * (0.75 + 0.5 * up), {rows, cols: 1, wide: 0.3, rise: low + (88 - low) * up, bend: 25 + 70 * rnd(k + 0.6), fold: 0}), [q * cos(a), 0, q * sin(a)], [0, 360 * rnd(k + 0.8), 0]); });
      const sowOn = async (name, shapes, palette, points, {seed = 1, jitter = 0.25, spin = true, source} = {}) => { if (!source) await clear(...['', ' roots', ' scatter', ' spin'].map(p => name + p)); if (!points.length) return; const P = [], faces = points.map(([x, y, z, nx = 0, nz = 0], i) => { for (const [u, v] of [[-1, -1], [-1, 1], [1, 0]]) P.push(x + u * 0.002, y - (u * nx + v * nz) * 0.002, z + v * 0.002); return [3 * i, 3 * i + 1, 3 * i + 2]; });
        const onto = await put(name + ' roots', 'matte #2b3a16', {positions: P, faces}), object = source ?? await put(name, {color: '#ffffff', roughness: 0.75}, bare(shapes), {smooth: 60, at: points[0].slice(0, 3)}), before = (await tops()).map(o => o.id); if (!source) await tintParts(name, palette, seed);
        const r = await go('scene.scatter', {object, onto, count: points.length, seed, rotate: spin, scaleJitter: jitter, alignToNormal: true, live: true}); if (!r.ok) return; const scatter = r.data.objectId, {home, n} = await find(name); await go('scene.cloner.set', {cloner: scatter, targetMode: 'face'}); await go('scene.rename', {object: scatter, name: n + ' scatter'});
        for (const o of await tops()) if (home && !before.includes(o.id)) { if (o.id !== scatter) await go('scene.rename', {object: o.id, name: n + ' spin'}); await go('scene.reparent', {object: o.id, parent: home, keepWorld: true}); } };
      const growGrass = async (name, {at: place = [0, 0, 0], size: [w, d] = [2.4, 1.8], height = 0.1, earth = max(w, d) > 8 ? 0 : 0.12, free = [], seed = 1, greens = ['#466c1f', '#557b28', '#638a32', '#4f7324', '#70943c'], long = ['#5f8a2c', '#719a3c', '#82a348', '#547b28'], dry = ['#9a8e58', '#ab9c68', '#857f48'], ground = earth ? {lib: 'ph_dirt', tile: 1.2, color: '#8b7458'} : 'grass #8a9468'} = {}) => {
        const [X, Y, Z] = place.length > 2 ? place : [place[0], 0, place[1]], cell = max(0.08, sqrt(w * d / 6000)), big = cell / 0.08, N = 96, out = a => (1 + earth * (0.5 * sin(3 * a + seed) + 0.38 * sin(5 * a + seed * 2) + 0.2 * sin(11 * a + seed * 3) + 0.1 * sin(23 * a))) * 0.94 * (abs(cos(a)) ** 4 + abs(sin(a)) ** 4) ** -0.25, top = (x, z) => earth ? earth + earth * 0.16 * wave(x * 1.6, z * 1.6, seed) : 0.03 + 0.02 * wave(x, z, seed) - 1.6 * height * max(0, hypot(x / w * 2, z / d * 2) / out(Math.atan2(z / d, x / w)) - 0.8) / 0.15;
        const P = [], faces = [], M = 16, rows = [...times(M + 1, i => [i / M * 0.97, 1]), ...(earth ? times(7, i => [0.985, 1 - (i + 1) / 7]) : [])]; rows.forEach(([r, h], i) => times(N, j => { const a = 2 * PI * j / N, e = out(a) * (r + (i > M ? 0.022 * wave(a * 9, h * 5, seed) + 0.012 * (rnd(i * N + j) - 0.5) : 0)), x = w / 2 * cos(a) * e, z = d / 2 * sin(a) * e; P.push(x, top(x, z) * h, z); if (i) { const b = (j + 1) % N, o = (i - 1) * N; faces.push(i > 1 ? [o + j, o + b, o + N + b, o + N + j] : [o + j, o + N + b, o + N + j]); } }));
        await clear(name); await put(name + '/' + (earth ? 'Earth' : 'Turf'), ground, flatUv(P, faces), {smooth: 60, at: [X, Y, Z]});
        const off = typeof free === 'function' ? free : (b => (x, z) => b.some(b => x > b.lo[0] && x < b.hi[0] && z > b.lo[2] && z < b.hi[2]))(await Promise.all([free].flat().map(n => L.size(n)))), grid = (c, q, lo, hi) => { const pts = [], n = Math.ceil(w * q / c / 2), m = Math.ceil(d * q / c / 1.74);
        for (let i = -m; i <= m; i++) for (let j = -n; j <= n; j++) { const k = i * 977 + j, x = (j + 0.5 * (i & 1) + 0.4 * (rnd(k) - 0.5)) * c, z = (i + 0.4 * (rnd(k + 0.5) - 0.5)) * c * 0.87, a = Math.atan2(z / d, x / w), r = hypot(x / w * 2, z / d * 2) / out(a); if (r > lo && r < hi && ![[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]].some(([a, b]) => off(X + x + a * c / 2, Z + z + b * c / 2))) { const l = earth && 0.9 * max(0, (r - 0.78) / 0.17); pts.push([X + x, Y + (q > 1 ? 0 : top(x, z)) - 0.004, Z + z, l * cos(a), l * sin(a), wave(x * 2.2 / big ** 0.6, z * 2.2 / big ** 0.6, seed + 5), rnd(k + 0.9)]); } } return pts; };
        const pts = grid(cell, 1, -1, 0.95), f = big ** 0.45, near = p => earth || hypot(p[0] - X, p[2] - Z) < 17, sown = (part, n, r, h, w, colors, on, s, all = pts.filter(on)) => sowOn(name + '/' + part, tuftShape(Math.round(n * big ** 0.85), cell * r, height * h, w * f, {rows: earth ? 3 : 2, seed: s}), colors, all, {seed: seed + s});
        await sown('Short', 60, 0.75, 0.9, 0.006, greens, near, 1); await sown('Long', 26, 0.6, 1.6, 0.006, long, p => p[5] > 0 && near(p), 2); await sown('Far', 26, 0.75, 1.05, 0.011, [...greens, long[0]], p => !near(p), 4); if (max(w, d) >= 40) for (const [part, q, n, lo, hi] of [['Field', 3, 24, 0.86, 1.8], ['Plain', 6, 28, 1.7, 3.9]]) await sown(part, n, q * 0.75, 1.1, 0.02, [...greens, long[0]], 0, q + 2, grid(cell * q, 4, lo, hi)); await sown('Dry', 7, 0.6, 1.5, 0.004, dry, p => p[6] > 0.75 && near(p), 3); };
      const bloomShape = (r, {petals = 16, width = 0.32, cup = 12, bend = 20, wide = 0.62, heart = 0.28, rows = 3} = {}) => ({petals: times(petals, i => at(leafShape(r, r * width * (0.9 + 0.2 * rnd(i)), {rise: cup + 8 * rnd(i + 0.4), bend, wide, rows, fold: -8}), [0, 0, 0], [0, 360 * i / petals + 5 * rnd(i + 0.7), 0])), heart: at(orb(r * heart, 0.55), [0, r * 0.03, 0])});
      const green = {fern: ['#3f6b22', '#4f7f2a', '#5f9132', '#6fa03c'], hosta: ['#3c6a35', '#4b7d40', '#5b8f4a', '#6b9a4c'], lavender: ['#7d8f6a', '#8c9d78', '#6f8260'], daisy: ['#4a7427', '#5b8630', '#6b953a'], tulip: ['#5c8a4a', '#6b9856', '#4f7c40'], sunflower: ['#4a7a2c', '#5a8a36', '#689640'], reed: ['#5f8232', '#6f9038', '#829c46', '#a3a45c', '#557a2c'], bush: ['#2f5a1f', '#3b6b27', '#487a2f', '#558838']}, tone = {lavender: ['#7d5fb8', '#8f72c9', '#6a4ea6', '#a08ad6'], daisy: ['#f6f3ea', '#ece8dc'], tulip: ['#d8322c', '#e2493a', '#c22424'], sunflower: ['#f0b41c', '#f6c431', '#e89f12'], reed: ['#d9c7a3', '#e6d8b8', '#c9b48c'], bush: ['#f3a9c4', '#f7c2d5', '#e98bb0']};
      const bud = bare(G.lathe([[0, -1.9], [1, -0.3], [0.8, 0.9], [0, 1.9]], 4)), kinds = {
        fern: (h, k) => ({leaves: times(15, i => { const t = i / 14, l = h * (1 + 0.35 * t) * (0.9 + 0.2 * rnd(k + i)), rise = 86 - 24 * t, bend = 70 + 45 * t, n = 20, p = arc(l, rise, bend, n); return at([leafShape(l, l * 0.014, {rise, bend, wide: 0.12, fold: 0, rows: 10, cols: 1}), times(n - 2, j => { const [y, z, a] = p[j + 2], s = l * 0.24 * sin(PI * ((j + 1.2) / n) ** 0.62); return [1, -1].map(q => at(leafShape(s, s * 0.3 + 0.002, {rise: 6, bend: 34, rows: 3, wide: 0.35}), [0, y, z], [-a / rad, q * 66, 0])); })], [0, 0, 0], [0, 137.5 * i + k, 0]); })}),
        hosta: (h, k) => ({leaves: times(20, i => { const t = i / 19, l = h * (1 + 0.5 * t) * (0.9 + 0.2 * rnd(k + i)); return at(leafShape(l, l * 0.5, {rise: 84 - 26 * t, bend: 62 + 40 * t, stalk: 0.3, wide: 0.42, fold: 24, rib: 0.07, rows: 10, cols: 8}), [0, 0, 0], [0, 137.5 * i + k, 0]); })}),
        lavender: (h, k) => { const flowers = [], leaves = [...tuftShape(90, h * 0.12, h * 0.5, h * 0.022, {seed: k, rows: 4, low: 40})]; times(34, i => { const l = h * (0.8 + 0.3 * rnd(k + i)), rise = 88 - 26 * sqrt(i / 34), p = arc(l, rise, 12, 29), spin = [0, 137.5 * i + k, 0]; leaves.push(at(leafShape(l, h * 0.009, {rise, bend: 12, wide: 0.2, rows: 5, cols: 1, fold: 0}), [0, 0, 0], spin)); flowers.push(at(times(12, j => { const [y, z] = p[17 + j + (j > 1)], r = h * 0.0125 * (1.15 - 0.055 * j); return times(j > 10 ? 1 : 5, q => at(bud, j > 10 ? [0, y, z] : [r * 1.25 * cos(q * 1.257 + j), y, z + r * 1.25 * sin(q * 1.257 + j)], [0, 60 * q, 0], r)); }), [0, 0, 0], spin)); }); return {leaves, flowers}; },
        daisy: (h, k) => { const flowers = [], hearts = [], leaves = times(18, i => at(leafShape(h * (0.3 + 0.15 * rnd(k + i)), h * 0.11, {rise: 50 * rnd(k + i + 0.3) + 12, bend: 40, wide: 0.66, rows: 5}), [0, 0, 0], [0, 137.5 * i, 0])); times(9, i => { const l = h * (0.75 + 0.3 * rnd(k + i)), rise = 86 - 20 * sqrt(i / 9), [y, z, a] = arc(l, rise, 14, 6).at(-1), b = bloomShape(h * 0.16, {petals: 19}), place = s => at(at(s, [0, y, z], [90 - a / rad - 8, 0, 0]), [0, 0, 0], [0, 137.5 * i + k, 0]); leaves.push(at(leafShape(l, h * 0.016, {rise, bend: 14, wide: 0.5, rows: 6, fold: 40}), [0, 0, 0], [0, 137.5 * i + k, 0])); flowers.push(place(b.petals)); hearts.push(place(b.heart)); }); return {leaves, flowers, hearts}; },
        tulip: (h, k) => { const flowers = [], leaves = []; times(5, i => { const l = h * (0.85 + 0.2 * rnd(k + i)), rise = 88 - 5 * i, foot = [h * 0.09 * cos(2.4 * i), 0, h * 0.09 * sin(2.4 * i)], spin = [0, 137.5 * i + k, 0], [y, z] = arc(l, rise, 5, 4).at(-1), r = h * 0.2; leaves.push(at([pipe(arc(l, rise, 5, 4).map(([y, z]) => [0, y, z]), h * 0.011, {sides: 8, bend: 0}), times(2, j => at(leafShape(l * 0.8, h * 0.13, {rise: 76, bend: 34, wide: 0.35, fold: 32, rows: 8, cols: 4}), [0, 0, 0], [0, 180 * j + 60, 0]))], foot, spin)); flowers.push(at(at(times(6, j => at(leafShape(r, r * 0.72, {rise: 34 + 6 * (j % 2), bend: -66, wide: 0.5, fold: 20, rows: 7, cols: 4}), [0, 0, 0], [0, 60 * j, 0], j % 2 ? 0.94 : 1)), [0, y - 0.003, z]), foot, spin)); }); return {leaves, flowers}; },
        sunflower: (h, k) => { const line = [[0, 0, 0], [0.01 * h, h * 0.4, 0], [0, h * 0.86, 0], [0, h * 0.93, h * 0.035]], b = bloomShape(h * 0.14, {petals: 30, width: 0.26, heart: 0.5, bend: 30, rows: 4}), face = s => at(at(s, [0, h * 0.935, h * 0.055], [72, 0, 0]), [0, 0, 0]); return {leaves: [pipe(line, h * 0.009, {bend: h * 0.1, sides: 10}), face(at(orb(h * 0.078, 0.4, 16), [0, -h * 0.012, 0])), times(9, i => at(leafShape(h * (0.24 - 0.012 * i), h * (0.17 - 0.009 * i), {rise: 38, bend: 80, stalk: 0.25, wide: 0.36, fold: 14, rib: 0.06, rows: 9, cols: 6}), [0, h * (0.14 + 0.075 * i), 0], [0, 137.5 * i + k, 0]))], flowers: face([b.petals, at(b.petals, [0, 0.002 * h, 0], [0, 6, 0], 0.88)]), hearts: face(b.heart)}; },
        reed: (h, k) => ({leaves: tuftShape(240, h * 0.08, h * 1.05, h * 0.017, {seed: k, rows: 7, low: 58}), flowers: times(13, i => { const l = h * (1.05 + 0.25 * rnd(k + i)), rise = 88 - 20 * sqrt(i / 13), p = arc(l, rise, 24, 30); return at([leafShape(l, h * 0.009, {rise, bend: 24, wide: 0.3, rows: 8, cols: 1, fold: 0}), times(160, j => { const [y, z, a] = p[19 + (j / 14.6 | 0)]; return at(leafShape(h * 0.09 * (1 - 0.6 * abs(j / 80 - 1)), h * 0.0075, {rise: 58, bend: 30, rows: 2, cols: 1, fold: 0, wide: 0.4}), [0, y, z], [90 - a / rad, 137.5 * j, 0]); })], [0, 0, 0], [0, 137.5 * i + k, 0]); })}),
        bush: (h, k) => { const n = 1200, r = h * 0.55, spot = (i, n, q) => { const v = 1 - 1.75 * (i + 0.5) / n, c = sqrt(1 - v * v), a = 2.39996 * i, e = q * (1 + 0.13 * wave(3 * c * cos(a), 3 * c * sin(a) + 2 * v, k)); return [[r * e * c * cos(a), r * (0.82 + 0.92 * e * v), r * e * c * sin(a)], [90 - Math.asin(v) / rad, 90 - a / rad]]; };
          return {leaves: times(n, i => { const [p, [tilt, turn]] = spot(i, n, 0.9 + 0.13 * rnd(k + i)); return at(at(at(leafShape(h * 0.13, h * 0.074, {rise: 62, bend: 40, rows: 3, wide: 0.5}), [0, 0, 0], [0, 360 * rnd(k + i + 0.2), 0]), [0, 0, 0], [tilt, 0, 0]), p, [0, turn, 0]); }), core: at(G.icosphere(r * 0.9, 2), [0, r * 0.86, 0], [0, 0, 0], [1, 0.94, 1]), flowers: times(40, i => { const [p, [tilt, turn]] = spot(i, 40, 1.06); return at(at(times(2, q => at(bloomShape(h * 0.045, {petals: 6, width: 0.95, wide: 0.6, cup: 14 + 34 * q}).petals, [0, 0, 0], [0, 30 * q, 0], 1 - 0.35 * q)), [0, 0, 0], [tilt, 0, 0]), p, [0, turn, 0]); })}; }};
      const growPlant = async (name, kind, {at: places = [0, 0], height = 0.4, seed = 1, leaves = green[kind], flowers = tone[kind], hearts = kind === 'sunflower' ? '#4a2c14' : '#e9b21e'} = {}) => { if (!kinds[kind]) throw Error('there is no plant "' + kind + '", take one of ' + Object.keys(kinds).join(', '));
        const [group, own] = name.split('/'), [earth] = (await find(group + '/Earth')).ids, y = earth ? (await mixos.scene.bounds(earth)).max.y - 0.035 : 0, k = seed * 31, face = kind === 'sunflower', colors = {leaves, flowers, hearts, core: '#1f3a15'}, ids = []; await clear(...['', ' flowers', ' hearts', ' core', ' roots', ' scatter', ' spin'].map(p => name + p));
        const spots = [places].flat(typeof places[0] === 'number' ? 0 : 1).map(p => p.length > 2 ? p : [p[0], y, p[1]]), many = spots.length > 1; for (const [part, s] of Object.entries(kinds[kind](height, k))) if (colors[part]) { const n = part === 'leaves' ? name : name + ' ' + part; ids.push(await put(n, {color: '#ffffff', roughness: 0.65}, at(bare(s), spots[0], [0, (rnd(k + 0.5) - 0.5) * (face ? 40 : 360), 0]), {smooth: 60})); await tintParts(n, colors[part], seed); }
        if (many) { const [x, y, z] = spots[0], source = (await go('scene.create', {type: 'group', name: own + ' plant', position: {x, y, z}})).data.id; await go('scene.setTransform', {object: source, position: {x, y, z}}); for (const object of ids) await go('scene.reparent', {object, parent: source, keepWorld: true}); await sowOn(name, 0, 0, spots, {seed, jitter: 0.15, spin: !face, source}); } };
      return {growGrass, growPlant, leafShape, bloomShape, tuftShape, tintParts, sowOn};
    });
    Back: "green kit ready".
1. A patch, up to 8 m: `await growGrass('Patch', {size: [2.4, 1.8]})`, a piece of turf on dark soil with an uneven edge: short blades, longer ones in clumps, a few dry ones. at: [x, z], its middle. height: 0.1 by itself, 0.05 is mown, 0.2 is wild. earth: how high the soil is, 0.12 by itself. seed: another outline. On its own it stands best in the studio. See <garden>.
2. Grass all around a house, over 8 m: `await growGrass('Lawn', {size: [60, 50]})`. It has no soil. From 40 m on it runs on by itself to the horizon, so around a house never a smaller one, that is an island on a bare plain; one under 40 m ends at its size, for a garden inside a fence. Blades under a house are hidden in it. The ground behind it takes the same green: `await stage({light: 'day', ground: 'grass #b4bc92'})`. Paving that is in the way goes first: `await clear('Surroundings/Paving')`.
    - free: what lies flat and must not be grown over, parts by name: free: ['Garden/Terrace'], or a rule that is true where no grass may grow: free: (x, z) => Math.abs(x) < 0.5 && z > 5 && z < 11.5, here for stepping stones from the door to the front.
3. A plant: `await growPlant('Patch/Fern', 'fern', {at: [-0.6, -0.35], height: 0.5})`. at: [x, z], its foot goes into the soil of its patch by itself; [x, y, z] for a pot. Several of one kind are one call: at: [[0.35, -0.5], [0.62, -0.42]].
    - The kinds, each with a good height: 'fern' 0.5; 'hosta' 0.35, broad leaves; 'reed' 0.8, ornamental grass with plumes; 'bush' 0.9, round, with small blossoms; 'lavender' 0.5; 'daisy' 0.25; 'tulip' 0.4; 'sunflower' 1.6.
    - Another colour is a list of two to four that lie close together, every leaf takes one of them: flowers: ['#c22a34', '#a81f2b', '#d43c44'], leaves: [...]. flowers: null: no blossoms.
4. A plant that is not in this list is made of shapes for `put`, material 'matte #ffffff'. Each starts at 0 and grows to the front:
    - `leafShape(length, width, {rise, bend, fold, wide, stalk, rows, cols})`: rise: 90 straight up, 0 flat. bend: by how many degrees it arches over. fold: its two halves like an open book. wide: where it is widest, 0.25 a blade, 0.42 a leaf, 0.65 a spoon or a petal. stalk: 0.3 of it is a thin stem.
    - `tuftShape(n, r, height, width)`: n blades out of one foot. `bloomShape(r, {petals, width, cup})`: {petals, heart}, looking up; cup: 60 is half closed.
    - `await tintParts('Pot/Agave', ['#5b7f6a', '#6d9079', '#4d7060'])` then gives every leaf its own green. The leaves stand in a spiral, 137.5 degrees from one to the next, the inner ones upright: `await put('Pot/Agave', 'matte #ffffff', times(26, i => at(leafShape(0.4 + 0.008 * i, 0.1, {rise: 86 - 2.6 * i, bend: 20, fold: 24}), [0, 0.28, 0], [0, 137.5 * i, 0])))`.
    - `await sowOn('Lawn/Clover', shapes, colours, [[x, y, z], ...])` puts one small thing on hundreds of places, its lowest point there, each turned another way.
5. Judge it close up: is the soil covered everywhere? Does every plant come out of the grass, not lie on it? Tall ones behind, low ones in front, no two at the same height?
</green>

<building>
Houses, hotels, towers: the house kit. Send it when the answer "ready, kits here: ..." does not name it:
    run_script {"id": 1, "type": "action", "value": "..."}
    return mxKit('house', L => {
      const {go, all, tops, named, clear, add, stage} = L;
      let grow = 0; const built = [], part = async (name, mat, boxes) => { const e = 0.003 * grow++, positions = [], faces = [], cornerUvs = [], Q = [[-1,0,1],[1,0,1],[1,1,1],[-1,1,1],[-1,0,-1],[1,0,-1],[1,1,-1],[-1,1,-1]];
        for (const [w, h, d, x, y, z] of boxes) { const n = positions.length; for (const [a, b, c] of Q) positions.push([x + a * (w / 2 + e), y + b * h + (2 * b - 1) * e, z + c * (d / 2 + e)]);
          for (const [k, ...f] of [[0,0,1,2,3],[0,5,4,7,6],[1,1,5,6,2],[1,4,0,3,7],[2,3,2,6,7],[2,4,5,1,0]]) { faces.push(f.map(i => n + i)); for (const i of f) { const p = positions[n + i]; cornerUvs.push(k === 1 ? p[2] : p[0], k === 2 ? p[2] : p[1]); } } }
        return add('model.createMesh', {name, positions, faces, cornerUvs, smoothAngle: 35}, mat); };
      const building = async ({name = 'House', at: [X, Z] = [0, 0], size: [W, D] = [15, 9], storeys = 3, storey = 3.2, bays = [5, 3], opening: [ow, oh, sill] = [1.7, 2, 0.6], door = bays[0] / 2 - 0.5, doorWidth: dw = 2.2, sign, balconies = [], blank = () => false, roof, wall = {lib: 'Bricks005', tile: 1.6}, trim = {color: '#d3cabb', roughness: 0.8}, frame = {color: '#1b1d1f', roughness: 0.4}}) => {
        if (door === null) door = false; const B = 0.4, T = 0.4, TOP = B + storeys * storey, bx = W / bays[0], dx = (door + 0.5) * bx - W / 2, L = {walls: [], trim: [], frames: [], glass: [], dark: [], lit: []}, ids = [];
        ow = Math.min(ow, bx - 0.3, D / bays[1] - 0.3); oh = Math.min(oh, storey - sill - 0.2);
        const now = await all(); if (now.some(g => !g.parentId && named(g, [name]) && !now.some(o => o.parentId === g.id && o.name.startsWith(name + ' walls')))) throw Error('"' + name + '" is something else in this scene, take another name'); await clear(name);
        const front = (k, w, h, d, u, y, v) => L[k].push([w, h, d, X + u, y, Z + D / 2 + v]);
        [[W, bays[0], (u, v) => [u, D / 2 + v]], [W, bays[0], (u, v) => [-u, -D / 2 - v]], [D, bays[1], (u, v) => [W / 2 + v, -u]], [D, bays[1], (u, v) => [-W / 2 - v, u]]].forEach(([len, n, spot], s) => {
          const bay = len / n, on = (k, w, h, d, u, y, v) => { const [x, z] = spot(u, v); L[k].push(s > 1 ? [d, h, w, X + x, y, Z + z] : [w, h, d, X + x, y, Z + z]); };
          for (let f = 0; f < storeys; f++) {
            const y = B + f * storey, a = y + sill; if (f) on('trim', len + 0.12, 0.16, 0.1, 0, y - 0.1, 0.02);
            on('walls', len, sill, T, 0, y, -T / 2); on('walls', len, storey - sill - oh, T, 0, a + oh, -T / 2);
            for (let i = 0; i <= n; i++) { const w = (bay - ow) / (i % n ? 1 : 2); on('walls', w, oh, T, i * bay - len / 2 + (i === 0 ? w / 2 : i === n ? -w / 2 : 0), a, -T / 2); }
            for (let i = 0; i < n; i++) { const u = (i + 0.5) * bay - len / 2;
              if ((!s && !f && door !== false && Math.abs(u - dx) < (dw + 0.6 + ow) / 2) || blank(s, f, i)) { on('walls', ow, oh, T, u, a, -T / 2); continue; }
              on('glass', ow, oh, 0.04, u, a, -0.24); on('trim', ow + 0.24, 0.1, 0.34, u, a - 0.08, -0.06); on((i * 7 + f * 5 + s * 3) % 4 < 2 ? 'lit' : 'dark', ow + 0.5, oh + 0.3, 0.05, u, a - 0.1, -1);
              for (const q of [0.04 - ow / 2, ow / 6, ow / 2 - 0.04]) on('frames', 0.08, oh, 0.1, u + q, a, -0.22);
              for (const q of [0, oh - 0.08]) on('frames', ow, 0.08, 0.1, u, a + q, -0.22); } }
          if (roof) on('trim', len + 0.3, 0.2, 0.3, 0, TOP - 0.2, 0); else { on('walls', len, 0.8, 0.3, 0, TOP, -0.15); on('trim', len + 0.2, 0.12, 0.5, 0, TOP + 0.8, -0.15); } });
        L.trim.push([W - 0.5, 0.3, D - 0.5, X, TOP - 0.1, Z], [W + 0.3, B, D + 0.3, X, 0, Z]);
        for (const [f, first, count] of balconies || []) { const w = count * bx - 0.5, u = (first + count / 2) * bx - W / 2, y = B + f * storey; front('trim', w, 0.18, 1.4, u, y + 0.1, 0.7); front('glass', w - 0.1, 0.95, 0.03, u, y + 0.28, 1.34); front('frames', w, 0.06, 0.08, u, y + 1.23, 1.34);
          for (const e of [0.05 - w / 2, w / 2 - 0.05]) { front('glass', 0.03, 0.95, 1.3, u + e, y + 0.28, 0.68); front('frames', 0.08, 0.06, 1.4, u + e, y + 1.23, 0.68); } }
        if (door !== false) { const n = Math.max(1, Math.round(dw / 1.1)), leaf = (dw - 0.12) / n; front('trim', dw + 0.6, 3, 0.5, dx, B, 0.05); front('trim', dw + 1, 0.2, 1.5, dx, 0, 0.9); front('trim', dw + 0.6, 0.2, 1, dx, 0.2, 0.65); front('frames', dw, 2.6, 0.1, dx, B, 0.27); front('frames', dw + 1.2, 0.16, 1.7, dx, B + 3, 0.85);
          for (let i = 0; i < n; i++) { const u = dx - dw / 2 + 0.06 + (i + 0.5) * leaf; front('lit', leaf - 0.14, 2.2, 0.04, u, B + 0.2, 0.31); front('frames', 0.06, 0.9, 0.08, u + (i % 2 ? -0.38 : 0.38) * leaf, B + 0.8, 0.36); } }
        for (const [k, mat] of Object.entries({walls: wall, trim, frames: frame, glass: {color: '#8fb0bc', roughness: 0.03, metalness: 0.3, opacity: 0.28}, dark: {color: '#4a4740', roughness: 1}, lit: {color: '#f0dcb4', emissive: '#ffcf8a', emissiveIntensity: 0.45}})) if (L[k].length) ids.push(await part(name + ' ' + k, mat, L[k]));
        if (roof) { const long = W >= D, [a, l] = long ? [D, W] : [W, D], {rise = a * 0.31, ...tiles} = roof;
          for (const [n, width, depth, height, mat] of [[' roof', a + 1, l + 0.4, rise, tiles], [' gables', a, l + 0.44, rise * a / (a + 1), wall]]) ids.push(await add('model.newPrimitive', {shape: 'roof', name: name + n, width, depth, height, position: {x: X, y: TOP, z: Z}, rotation: {x: 0, y: long ? Math.PI / 2 : 0, z: 0}}, mat)); }
        if (sign) { const [text, color = '#ffffff'] = [].concat(sign), light = [1, 3, 5].reduce((n, i) => n + parseInt(color.slice(i, i + 2), 16), 0) > 380;
          ids.push(await part(name + ' board', {color: light ? '#22262b' : '#efeae0', roughness: 0.7}, [[0.46 * text.length + 0.5, 0.75, 0.08, X + dx, B + 3.15, Z + D / 2 + 1.5]]), await add('model.createText', {text, name: name + ' sign', fontSize: 0.6, depth: 0.1, align: 'center', position: {x: X + dx, y: B + 3.31, z: Z + D / 2 + 1.6}}, {color, roughness: 0.4})); }
        await go('scene.group', {name, objects: ids.filter(Boolean)}); built.push(name); console.log(name + ' stands: front wall at z ' + (Z + D / 2) + ', walls up to y ' + TOP.toFixed(1) + (door === false ? '' : ', door at x ' + (X + dx).toFixed(1)));
      };
      const surroundings = async ({of = built.length && built, light = 'day', ground = {lib: 'Concrete003', tile: 3}, street = false, trees = ['linden-1', 'maple-1', 'oak-1'], car = {style: 'sedan', color: '#7a1f1c'}, world} = {}) => {
        const own = ['Surroundings', 'Ground', 'Street view', 'Entrance view'], [left, right, behind] = trees || [], ids = of || (await tops()).filter(o => !/camera|light/.test(o.type) && !named(o, own)).map(o => o.id);
        if (!ids.length) throw Error('surroundings: no building stands in the scene'); const b = await Promise.all(ids.map(n => mixos.scene.bounds(n))), edge = (k, a) => Math[k](...b.map(b => b[k][a])); await clear(...own); await stage({light, y: -0.12, world}); const before = (await tops()).map(o => o.id);
        const x0 = edge('min', 'x'), x1 = edge('max', 'x'), z0 = edge('min', 'z'), z1 = edge('max', 'z'), H = edge('max', 'y'), W = x1 - x0, x = (x0 + x1) / 2, z = (z0 + z1) / 2, far = 2.2 * Math.max(H, 0.6 * W) + (z1 - z0) / 2, aim = 0.5 * H + 0.3 * Math.max(0, 0.6 * W - H);
        await part('Paving', ground, [[W + 6, 0.2, z1 - z0 + 6, x, -0.2, z + 2]]);
        for (const [tree, height, u, v] of [[left, 8, x0 - 4, z1 - 3], [right, 7, x1 + 4.5, z1 - 6], ...[[-9, 9], [8, 12], [-24, 7], [22, 9], [-40, 21], [-16, 29]].map(([u, v]) => [behind, 11, x + u, z0 - v])]) if (tree) await go('scene.addTree', {tree, height, position: {x: u, y: -0.12, z: v}});
        if (street) { await part('Road', {lib: 'Asphalt010', tile: 4}, [[1190, 0.2, 7, x, -0.21, z1 + 8.5]]); await part('Road lines', {color: '#e8e8e2', roughness: 0.8}, Array.from({length: 40}, (_, i) => [2.4, 0.02, 0.14, x - 117 + i * 6, -0.015, z1 + 8.5])); }
        if (car) await go('scene.addCar', {name: 'Car', position: {x: x + 0.35 * W, y: street ? -0.01 : 0, z: z1 + (street ? 6.8 : 2.4)}, turn: 90, ...car});
        await go('scene.group', {name: 'Surroundings', objects: (await tops()).map(o => o.id).filter(id => !before.includes(id))});
        for (const [name, p, t, focalLength] of [['Entrance view', [x - 3.5, 1.9, z1 + 7], [x, 1.7, z1], 35], ['Street view', [x + 0.55 * far, 0.35 * H, z + 0.83 * far], [x, aim, z], 31]]) await go('scene.createCamera', {name, position: {x: p[0], y: p[1], z: p[2]}, target: {x: t[0], y: t[1], z: t[2]}, focalLength});
        await go('scene.lookThrough', {camera: 'Street view'}); console.log('surroundings stand, the picture is "Street view"');
      };
      return {part, building, surroundings};
    });
    Back: "house kit ready".
1. The house alone, judged and turned like every other component:
    await clear(); await building({name: 'House', size: [15, 9], storeys: 3, storey: 3.2, bays: [5, 3], opening: [1.7, 2, 0.6], balconies: [[1, 3, 2], [2, 0, 2]], wall: {lib: 'Bricks005', tile: 1.6}, trim: {color: '#d3cabb', roughness: 0.8}, frame: {color: '#1b1d1f', roughness: 0.4}}); await turn('House');
   Back: "House stands: front wall at z 4.5, walls up to y 10.0, door at x 0.0". What you leave out has the value above, but no balconies, no sign and a flat roof.
    - name: the same name again replaces that building, a new name puts one more there. at: [x, z], its middle. size: [width, depth]. storeys, storey: how many, and the height of one (3 to 3.6).
    - bays: windows side by side, [front and back, sides]. opening: [width, height, sill] of a window; large ones are [2.8, 2.4, 0.4].
    - door: in the middle by itself; a number is the bay from the left (0, 1, 2), false is none. doorWidth: 1.1 for one leaf, 2.2 for two, 3.3 for three. sign: ['HOTEL', '#ffffff'] over the door.
    - balconies: [[storey, first bay, how many bays], ...] on the front; the ground floor is storey 0. blank: (side, storey, bay) => side === 3, true where the wall has no window; side 0 is the front, 1 the back, 2 the right, 3 the left.
    - roof: {lib: 'ph_clay_roof_tiles_02', rise: 3} is pitched, 3 m high. wall, trim, frame: one material each.
2. Then what breaks the plain box, one by one: a wing or a tower as a second `building` beside or into the first, a chimney, columns:
    await building({name: 'Tower', at: [-7.5, 1], size: [4.6, 4.6], storeys: 4, bays: [1, 1], door: false, wall: {lib: 'ph_stone_wall'}, roof: {lib: 'ph_grey_roof_tiles', rise: 2.4}}); await turn(['House', 'Tower']);
    await put('Chimney', {lib: 'Bricks005', tile: 1.6}, at(box(0.9, 3.4, 0.9, 0), [4, 10.1, 1.2])); await turn(['House', 'Chimney']);
3. The whole thing from four sides: `await check(); await look(['House', 'Tower', 'Chimney'])`. Windows on every wall, the wing goes into the house, the chimney stands on the roof.
4. Last what is around it: `await surroundings({trees: ['linden-1', 'maple-1', 'oak-1'], car: {style: 'sedan', color: '#7a1f1c'}}); await look()`: paving, lawn, trees, a car, sun, sky and two cameras, "Street view" with the whole house and "Entrance view". It measures the buildings and stands around them. Sent again it replaces itself.
    - light: 'day' | 'evening' | 'night'. street: true puts a road in front. ground: the paving. trees: [left, right, behind]. car: {style: 'sedan' | 'suv' | 'wagon' | 'taxi', color}. null leaves a tree or the car out. of: ['House'], only around these.
5. Or full grass around it instead of paving, trees and car, see <green>: `await stage({light: 'day', ground: 'grass #b4bc92'}); await growGrass('Lawn', {size: [60, 50]}); await turn('House')`, at the end `await shot('House', {from: [0.55, 0.14, 1], fill: 0.75, lens: 35}); await look()`.
</building>

<commands>
`await go(command, {...})` is every other command of the app. A wrong name answers "Did you mean ...", a wrong parameter answers with the list of right ones. The text of a command in full: `const r = await go('agent.findTools', {query: 'scene.scatter', page: 1}); console.log(r.observation)`.
1. A part has two names: 'Rocket/Fins' for the tools of the kits, its id for `go`: `const [object] = (await find('Rocket/Fins')).ids`.
2. `scene.setTransform` {object, position: {x, y, z}, rotation: {x, y, z} in radians, scale}; `scene.setMaterial` {object, color, roughness, unshare: true}; `scene.group` {name, objects}; `scene.delete` {objects}; `scene.save` {name}.
3. `scene.addCar` {style, color, name, position, turn}; `scene.addPerson` {name, position, rotationY}, one a call: it takes seven seconds.
</commands>

<render>
The picture with real light. Only when the person asks for a render, a photo or an image, as the last thing:
1. `await go('scene.render', {action: 'start'})` in a call of its own, without `look` or `turn` behind it. It renders what the camera sees ("Hero view", "Street view"): after a `turn` send `shot` first, with a house `await go('scene.lookThrough', {camera: 'Street view'})`.
2. `wait` 15 seconds, then judge it like the scene. The bar under it counts: 130 of 2048 are clean enough, a slow computer needs longer. Leave it on at the end, so that the person sees it.
3. "Save image" in that bar downloads it: only when the person wants the file. When the app asks for "Pro" there, close it and say so.
4. `await go('scene.render', {action: 'stop'})` brings the normal view back, before you build on.
</render>

<by_hand>
For one thing the person wants moved or changed in a scene of their own:
1. By [id]: type its name into "Search objects by name", `click` its row, then `input` with "enter": true into Position, Rotation or Scale X, Y, Z (metres, degrees). By script: `scene.setTransform`.
2. `ground_click` on a thing in the picture tells what it is: its name stands at the left above the picture. It takes the smallest piece (a wheel): click the row of the whole in the Outliner next.
3. `ground_drag` from the tip of one of its arrows (red x, green y, blue z) moves it along that arrow only, when the live picture of `turn` is closed.
</by_hand>
</3d_design>