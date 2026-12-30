<3d_Threejs_houses>
This belongs to the skill 3d_Threejs.md: houses, huts, towers, tents, walls of brick. It does not work alone: load 3d_Threejs.md and 3d_Threejs_tools.md too, the <start> and the <image_judgement> there come first. Trees, grass and fire of your own beside what a template already has: 3d_Threejs_nature.md. <building>
Houses, hotels, towers, walls of brick: the house kit. It needs form, nature, wild and tree too. All stand in 3d_Threejs_kits.md, for the case that the answer "ready, kits here: ..." does not name them.
1. The house alone, judged and turned like every other component:
    clear(); await building({name: 'House', size: [15, 9], storeys: 3, storey: 3.2, bays: [5, 3], opening: [1.7, 2, 0.6], balconies: [[1, 3, 2], [2, 0, 2]], wall: 'brick', trim: 'plaster #d3cabb', frame: 'matte #1b1d1f'}); await turn('House');
   Back: "House stands: front wall at z 4.5, walls up to y 10.0, door at x 0.0". What you leave out has the value above, but no balconies, no sign and a flat roof.
    - name: the same name again replaces that building, a new name puts one more there. at: [x, z], its middle. size: [width, depth]. storeys, storey: how many, and the height of one (3 to 3.6).
    - bays: windows side by side, [front and back, sides]. opening: [width, height, sill] of a window; large ones are [2.8, 2.4, 0.4].
    - door: in the middle by itself; a number is the bay from the left (0, 1, 2), false is none. doorWidth: 1.1 for one leaf, 2.2 for two, 3.3 for three. sign: ['HOTEL', '#ffffff'] over the door.
    - balconies: [[storey, first bay, how many bays], ...] on the front; the ground floor is storey 0. blank: (side, storey, bay) => side === 3, true where the wall has no window; side 0 is the front, 1 the back, 2 the right, 3 the left.
    - roof: 'tiles' with rise: 3 is pitched, 3 m high, every tile a real one. wall, trim, frame: one material each.
2. Then what breaks the plain box, one by one: a wing or a tower as a second `building` beside or into the first, a chimney, columns:
    await building({name: 'Tower', at: [-7.5, 1], size: [4.6, 4.6], storeys: 4, bays: [1, 1], door: false, wall: 'stone', roof: 'tiles #4b4e55', rise: 2.4}); await turn(['House', 'Tower']);
    await put('Chimney', 'brick', at(box(0.9, 3.4, 0.9, 0), [4, 10.1, 1.2])); await turn(['House', 'Chimney']);
3. `await bricks('Wall/Left', '#a24a33', [width, height], {at: [x, y, z], turn, brick: [0.24, 0.071, 0.115], gap, mortar, holes: [[x, y, w, h]], seed})`: a wall of single bricks, each a little different, for what stands near the camera. `blocks(name, material, [[width, height, depth, x, y, z], ...])`: hundreds of plain boxes as one light part (frames, sills, railings, slabs), x and z are their middle, y their underside, the pattern runs on from box to box.
4. The whole thing from four sides: `check(); await look(['House', 'Tower', 'Chimney'])`. Windows on every wall, the wing goes into the house, the chimney stands on the roof.
5. Last what is around it: `await surroundings({trees: ['linden', 'maple', 'oak'], car: {color: '#7a1f1c'}}); await look()`: paving, lawn, trees, a car, sun, sky and two cameras, "Street view" with the whole house and "Entrance view". It measures the buildings and stands around them. Sent again it replaces itself.
    - light: 'day' | 'evening' | 'night'. street: true puts a road in front. ground: the paving. trees: [left, right, behind]. null leaves a tree or the car out. of: ['House'], only around these. Another car: `await car('Car 2', {color, at, turn})`.
</building>

<templates>
Things that were built with these numbers and looked right. Every numbered block is ONE component and ONE call: put it between `return await three(async () => {` and `})`, judge its picture, turn it with `ground_drag`, judge again, put it right, and only then send the next block. Change what the request wants different before you send it. "kits:" says what must be there besides base, light, stage and camera.

<hut>
A log cabin in the forest, 6 by 5 m, ridge 4.6 m, porch to +z. kits: form, nature, wild, tree.
1. Log walls:
    clear(); ({sin, cos, abs, min, max, sign} = Math); two = f => [-1, 1].map(f); brown = l => `hsl(30, 20%, ${l}%)`; slab = (w, h, d, x, y, z) => at(box(w, h, d, 0.01), [x, y, z]);
    paper = async (tile, vars, c) => { const t = map(await draw(1024, 1024, `void main() { ${vars}; gl_FragColor = vec4(${c}, 1.); }`), 1 / tile, true); return new THREE.MeshStandardMaterial({map: t, bumpMap: t}); };
    GRAIN = await paper(1.2, 'float g = F(p, vec2(3., 90.)), r = F(p, vec2(2., 9.)), s = S(.72, .9, N(p, vec2(5., 70.)))', 'vec3(1., .91, .8) * (.4 + .6 * g + .5 * r) * (1. - .6 * s)'); GRAIN.userData.long = 1;
    END = await paper(3, 'vec2 q = fract(p + .5) - .5 + .012 * F(p, 30.); float r = length(q)', 'vec3(.78, .66, .5) * (.75 + .2 * sin(r * 190.) - .7 * S(.008, .0, abs(atan(q.y, q.x)) * r))');
    disc = new THREE.CircleGeometry(1, 28); wood = c => { const m = GRAIN.clone(); m.color.set(c); return m; };
    log = (a, b, r, k = 0, bow = 0.03) => pipe(times(6, i => a.map((v, q) => v + (b[q] - v) * i / 5 + bow * sin(i * 0.628) * (rnd(i * 3.1 + q + k) - 0.5))), r, {bend: 0.05});
    on = (a, d, u, y) => { a *= Math.PI / 180; return [u * cos(a) + d * sin(a), y, d * cos(a) - u * sin(a)]; };
    logs = [[], [], []]; ends = []; gaps = []; win = [-0.55, 0.55, 1.2, 2.2];
    for (const [a, w, d, ...open] of [[0, 3, 2.5, [-1.55, -0.45, 0, 2.4], [0.8, 1.9, 1.2, 2.2]], [180, 3, 2.5, win], [90, 2.5, 3], [270, 2.5, 3, win]]) for (let i = 0; i < (w < 3 ? 14 : 9); i++) {
      const k = i * 7 + a, y = (w < 3 ? 0.71 : 0.575) + 0.27 * i, r = 0.122 + 0.014 * rnd(k), h = y > 2.8 ? (4.3 - y) / 0.6 : w + 0.32 + 0.12 * rnd(k + 0.3), u = [-h, ...open.flatMap(([p, q, s, t]) => y < t && y > s ? [p, q] : []), h];
      for (let j = 0; u[j]; j += 2) { const p = max(u[j], -w), q = min(u[j + 1], w); logs[rnd(k + j) * 3 | 0].push(log(on(a, d, u[j], y), on(a, d, u[j + 1], y), r, k + j)); gaps.push([...on(a, d, (p + q) / 2, y + 0.09), a, [q - p, 1, 1]]); }
      two(s => ends.push([...on(a, d, s * (h + 0.004), y), [0, a + s * 90, 99 * k], r])); }
    for (const i of [0, 1, 2]) await put('Hut/Logs ' + i, wood(brown(36 + 12 * i)), logs[i]);
    await many('Hut/Ends', END, disc, ends); await many('Hut/Chinking', 'plaster #a98', box(1, 0.09, 0.15, 0), gaps); await turn('Hut');
   Judge: logs cross at the corners, pale ringed ends.
2. Field stones:
    STONE = warp(lump(0.52, {detail: 3}), p => p.map(v => sign(v) * abs(v * 2) ** 0.7 / 2)); posts = [-3, -1.8, -0.2, 1.4, 3]; list = posts.map(x => [x, 0.09, 4.45, 99 * x, [0.42, 0.24, 0.4], '#ccc']); k = 1;
    lay = (w, y, y1, a, d, x) => { while (y < y1 - 0.04) { const h = min(0.15 + 0.12 * rnd(k++), y1 - y); for (let u = -w / 2; u < w / 2 - 0.05;) { const l = min(0.18 + 0.3 * rnd(k++), w / 2 - u), p = on(a, d, u + l / 2, y + h / 2); p[0] += x; list.push([...p, [180 * (k % 2), a, 0], [l, h, 0.24], `hsl(35, 8%, ${55 + 30 * rnd(k + 0.5)}%)`]); u += l; } y += h; } };
    for (const a of [0, 180]) { lay(6.3, 0, 0.44, a, 2.53, 0); lay(5.1, 0, 0.58, a + 90, 3.05, 0); lay(1, 0, 1.9, a, 0.58, 3.5); lay(1.3, 0, 1.9, a + 90, 0.45, 3.5); lay(0.7, 1.9, 5.3, a, 0.38, 3.45); lay(0.86, 1.9, 5.3, a + 90, 0.3, 3.45); }
    await many('Hut/Stones', 'rock #ddd 3', STONE, list);
    await put('Hut/Mortar', 'plaster #999', [slab(6.05, 0.4, 5.05, 0, 0, 0), slab(0.95, 1.88, 1.25, 3.5, 0, 0), slab(0.68, 5.2, 0.8, 3.45, 0, 0), slab(0.95, 0.09, 1.1, 3.45, 5.3, 0), slab(0.8, 0.07, 0.95, 3.45, 5.7, 0), two(s => slab(0.1, 0.34, 0.8, 3.45 + s * 0.3, 5.38, 0))]); await turn('Hut', {yaw: 50});
   Judge: no two stones alike, the chimney outside on the right.
3. Shingle roof:
    roofY = z => z > 2.5 ? 3.62 - 0.24 * z : 4.52 - 0.6 * abs(z); down = (x, d) => [4.72, 2.5, 0, -3.2].map(z => [x, roofY(z) - d, z]); list = [];
    await put('Hut/Boards', wood('#876'), [slab(5.9, 0.05, 4.9, 0, 2.8, 0), bar(down(0, 0.02), [7.3, 0.03]), two(s => [bar(down(s * 3.66, 0.08), [0.04, 0.2]), at(box(7.46, 0.025, 0.2), [0, 4.51, s * 0.085], [s * 31, 0, 0])])]);
    await put('Hut/Rafters', wood('#987'), [times(13, i => pipe(down(-3.48 + i * 0.58, 0.1), 0.06)), [0, 1.4, -1.4].map(z => log([-3.62, roofY(z) - 0.29, z], [3.62, roofY(z) - 0.29, z], 0.12)), two(s => pipe(down(s * 3, 0.2).slice(1), 0.1))]);
    for (const [z0, z1, tilt] of [[0, 2.5, 28], [2.5, 4.8, 11], [0, -3.28, -28]]) for (let c = abs(z1 - z0); c > 0.02; c -= 0.15) for (let x = -3.72, k = c * 71 + z1; x < 3.68; k++) {
      const w = 0.09 + 0.11 * rnd(k), l = min(0.44, c * 1.15), z = z0 + sign(z1) * (c - l * 0.43 + 0.05 * rnd(k + 0.4)), m = min(1, max(0, 5 * noise(x * 1.1 + 9, 1, z * 1.1) + 2 * rnd(k + 0.7) - 4)); x += w;
      if (x < 3 || abs(z) > 0.45) list.push([x - w / 2, roofY(z) + 0.026, z, [tilt, 0, 2 * rnd(k + 0.6) - 1], [w * 7, 1 + m, l / 0.44], `hsl(${30 + 40 * m}, ${14 + 14 * m}%, ${(24 + 24 * rnd(k + 0.2)) * (1 - 0.4 * m)}%)`]); }
    await many('Hut/Shingles', wood('#fff'), box(0.142, 0.014, 0.44, 0), list); await turn('Hut');
   Judge: uneven shingles, moss, rafters under the eaves.
4. Porch:
    z = 4.45; await many('Hut/Floor', wood('#ddd'), box(0.142, 0.035, 2), times(42, i => [-2.99 + i * 0.146, 0.385, 3.62, 0, 1, brown(45 + 20 * rnd(i))]));
    await put('Hut/Porch', wood('#876'), [log([-3.15, 0.29, z], [3.15, 0.29, z], 0.09), log([-3.55, 2.3, z], [3.55, 2.3, z], 0.1), posts.map(x => [log([x, 0.2, z], [x, 2.3, z], 0.085, x, 0.05), two(s => abs(x + s) < 3.2 && log([x, 1.8, z], [x + 0.36 * s, 2.24, z], 0.04))]), two(s => slab(1.5, 0.19 + s * 0.07, 0.3, -1, 0, 4.85 - s * 0.15))]);
    await put('Hut/Railing', wood('#876'), [[-3, 1.2, 0], [-0.2, 1.6, 0], [1.4, 1.6, 0], [-3, 0, -1.8], [3, 0, -1.8]].map(([x, u, v]) => { const p = (t, y) => [x + u * t, y, z + v * t]; return [[1.25, 0.58].map(y => log(p(0, y), p(1, y), 0.04, x + y + v, 0.08)), times(8, i => log(p((i + 1) / 9, 0.56), p((i + 0.7 + 0.6 * rnd(i + x)) / 9, 1.25), 0.02, i * 7 + x, 0.14))]; })); await turn('Hut');
   Judge: posts on stones carry the roof, crooked railing.
5. Door and windows:
    all = s => [[0, 2.5, 1.35, 1.24], [180, 2.5, 0, 1.24], [270, 3, 0, 1.11]].map(([a, d, u, y]) => at(s, on(a, d, u, y), [0, a, 0]));
    await put('Hut/Frames', wood('#654'), [all([two(s => [slab(0.09, 1.1, 0.3, s * 0.52, 0, 0), slab(1.3, 0.09, 0.34, 0, 0.5 + s * 0.53, 0)]), slab(0.04, 1, 0.05, 0, 0, 0), slab(1, 0.04, 0.05, 0, 0.5, 0)]), two(s => slab(0.12, 1.98, 0.32, s * 0.54 - 1, 0.4, 2.52)), slab(1.3, 0.12, 0.34, -1, 2.3, 2.52)]);
    await put('Hut/Door', wood('#676'), [times(5, i => slab(0.19, 1.86, 0.05, -1.385 + i * 0.193, 0.45, 2.56)), all(two(s => times(4, i => slab(0.105, 1.08, 0.03, s * 0.83 - 0.165 + i * 0.11, 0, 0.17))))]);
    await put('Hut/Iron', 'rough-metal #222', [two(s => slab(0.85, 0.05, 0.012, -1.06, 1.35 + s * 0.6, 2.595)), slab(0.03, 0.2, 0.05, -0.62, 1.2, 2.6)]);
    await put('Hut/Curtains', {word: 'linen', color: '#fdb', emissive: '#742'}, all(two(s => bar(times(29, i => [s * (0.48 - i * 0.0085), 0.55, 0.02 * sin(i * 1.5) - 0.12]), [0.006, 1]))));
    add('Hut/Light', new THREE.PointLight('#fa5', 40), [0.3, 2.3, 0.2]); await turn('Hut');
   Judge: long hinges, curtains, warm light.
6. Firewood and tools:
    await many('Yard/Firewood', wood('#fff'), plate([[-0.075, -0.05], [0.075, -0.05], [0, 0.08]], 0.4, {round: 0.02}), times(120, i => [3.36 + 0.06 * rnd(i), 0.08 + (i / 12 | 0) * 0.105 + 0.03 * rnd(i + 0.4), 0.83 + i % 12 * 0.133, [360 * rnd(i + 0.1), 90, 0], 1 + 0.3 * rnd(i + 0.2), brown(55 + 30 * rnd(i + 0.3))]));
    await put('Yard/Logs', wood('#a86'), [log([3.5, 0, 2.47], [3.52, 1.35, 2.47], 0.04), log([2.2, 0, 6], [2.2, 0.56, 6], 0.25), log([2.24, 0.62, 6], [2.84, 1.03, 6.06], 0.017), log([0.75, 0.82, 2.95], [2.3, 0.82, 2.95], 0.13), [0.95, 2.1].map(x => log([x, 0.4, 2.95], [x, 0.8, 2.95], 0.09))]);
    await put('Yard/Top', END, at(disc, [2.2, 0.564, 6], [-90, 0, 0], 0.245));
    await put('Yard/Iron', 'rough-metal #444', [at(plate([[-0.03, -0.09], [0.03, -0.09], [0.07, 0.1], [-0.06, 0.1]], 0.03), [2.24, 0.62, 6], [0, 10, 218]), two(s => slab(0.13, 0.02, 0.24, -0.15, 1.73 + s * 0.13, 2.73))]);
    await put('Yard/Lantern', 'glow #fc7', slab(0.08, 0.25, 0.08, -0.15, 1.61, 2.78)); add('Yard/Light', new THREE.PointLight('#fb7', 2), [-0.15, 1.75, 3]); await turn(['Hut', 'Yard'], {yaw: 50});
   Judge: the axe in its block, the lantern by the door.
7. Four sides:
    check(); await look(['Hut', 'Yard']);
   Judge: the back as good as the front.
8. The picture:
    await stage({light: 'day', ground: 'leaves #7d7a48', sun: [50, 28], mist: ['#cdd5d2', 12, 48]});
    for (let i = 0; i < 11; i++) await tree('Forest/Tree ' + i, i % 5 === 1 ? 'birch' : 'conifer', {height: 12 + 5 * rnd(i + 0.5), at: on(100 - 19 * i, -9 - 6 * (i % 2) - rnd(i), 0, 0), color: '#687f3a'});
    await grass({at: [0, 0, 5], size: [28, 18], n: 14000, height: 0.2, color: '#77893f'});
    await many('Forest/Path', 'rock #aaa 3', STONE, times(14, i => [i % 2 / 2 - 1.2, 0.03, 5.7 + i * 0.42, 99 * i, [0.7 + 0.3 * rnd(i), 0.1, 0.5]]));
    await many('Forest/Ferns', {color: '#5d7f35'}, around(7, warp(plate(times(28, i => { const t = abs(i / 14 - 1); return [0.7 * (1 - t), sign(i - 14) * (i % 2 ? 0.02 : 0.13) * sin(3 * t)]; }), 0.004), ([x, y, z]) => [x, x - 1.2 * x * x + z, y], 1)), times(50, i => [(4.3 + 5 * rnd(i)) * (i % 2 * 2 - 1), 0, 17 * rnd(i + 0.4) - 8, 99 * i, 0.5 + 0.6 * rnd(i + 0.8)]));
    await smoke({at: [3.45, 5.75, 0], size: [2.6, 5, 2.6], rise: 3, thick: 2.5}); await shot('Hut', {eye: [6.8, 1.7, 11.5], aim: [0.7, 2.1, 1], lens: 32}); await look();
   Judge: like a photo, warm window, misty firs.
</hut>

<mansion>
A country house, 26 m wide, 12 deep, 12.6 high, front to +z. kits: form, tree.
1. Walls:
    clear(); brick = 'brick #87503e', stone = 'plaster #d3c7ae', lead = 'plastic #62676e', white = 'plastic #eeeae0', {sin, cos, abs} = Math;
    M = (part, mat, shapes, places) => many('House/' + part, mat, shapes, places); four = f => [-1,1].flatMap(k => [-1,1].flatMap(m => f(k, m, 90 - 90 * m)));
    cube = (w, h, d, x = 0, y = 0, z = 0) => at(box(w, h, d, .015), [x, y, z]); rect = (w, y, h) => [[-w / 2, y], [w / 2, y], [w / 2, y + h], [-w / 2, y + h]];
    plan = f => { const r = [[5.2,-6.4], [5.2,-5.4], [9.6,-5.4], [9.6,-6], [13,-6], [13,6], [9.6,6], [9.6,5.4], [5.2,5.4], [5.2,f]]; return [...r, ...r.map(([x, z]) => [-x, z]).reverse()]; };
    layer = ([f, d, y, h]) => loft([y, y + h].map(v => grow(plan(f), d).map(([x, z]) => [x, v, z])));
    WIN = four((k, m, a) => [[1.7,1], [5.6,.75]].flatMap(([y, h]) => [[3.1,6.4], [6.3,5.4], [8.5,5.4], [11.3,6], [13,1.4], [13,4.2]].map(([x, z]) => [k * x, y, m * z, x > 12 ? 90 * k : a, [1,h,1]])).concat([6.3,8.5].map(x => [k * x, 10.15, m * 4.6, a, [.75,.5,1]]))).concat([[0,5.6,6.4,0,[1,.75,1]], [0,5.6,-6.4,180,[1,.75,1]]]);
    await put('House/Walls', brick, layer([6.4,0,.9,7.3])); await cut('House/Walls', [WIN.map(([x, y, z, a, k]) => at(box(1.15, 2.6, 1.4, 0), [x, y, z], [0,a,0], k)), at(box(1.9, 3.5, 14, 0), [0,.92,0])]);
    await put('House/Stone', stone, [[6.4,.12,0,.92], [6.4,.07,4.94,.2], [6.4,.12,5.1,.07], [9.4,.06,8.1,.3], [9.4,.02,8.3,.54], [9.4,.38,9.02,.16], [9.4,.46,9.17,.13]].map(layer));
    rim = grow(plan(9.4), .1); await M('Dentils', stone, cube(.13, .15, .16), rim.flatMap(([x, z], i) => { const [p, q] = rim[(i + 1) % 20], n = Math.round(abs(p - x + q - z) / .24); return times(n, j => [x + (p - x) * j / n, 8.87, z + (q - z) * j / n]); }));
    await M('Quoins', stone, cube(1, 1, 1), four((k, m) => [[13.04,6,-.5], [9.56,6,.5], [5.24,6.4,-.5]].flatMap(([x, z, s]) => times(15, i => { const w = i % 2 ? .38 : .66; return [k * (x + s * w), .93 + .479 * i, m * (z - .48 + w / 2), 0, [w, .46, 1.04 - w]]; }))));
    await turn('House');
   Judge: middle and ends stand forward, a cornice all round.
2. Windows:
    await M('Sashes', white, at([plate(rect(1.15, 0, 2.6), .12, {edge: .01, holes: [rect(1.01, .09, 2.44)]}), cube(1.05, .06, .1, 0, 1.28), [.68,1.92].map(y => cube(1.05, .028, .06, 0, y)), [-.17,.17].map(x => cube(.028, 2.5, .06, x, .05))], [0,0,-.2]), WIN);
    await M('Panes', {word: 'glossy-plastic', color: '#1d282e', transparent: true, opacity: .5, roughness: .03}, cube(1.05, 2.5, .01, 0, .05, -.2), WIN);
    await M('Frames', stone, [at(plate(rect(1.56, -.1, 2.91), .24, {edge: .02, holes: [rect(1.12, 0, 2.58)]}), [0,0,-.05]), cube(1.7, .13, .4, 0, -.13), plate([[-.09,2.57], [.09,2.57], [.16,3], [-.16,3]], .3)], WIN);
    await M('Hoods', stone, at([cube(1.86, .09, .36, 0, 0, .13), plate([[-.93,.09], [.93,.09], [0,.42]], .3), plate([[-.95,.09], [-.95,.15], [0,.49], [.95,.15], [.95,.09], [0,.42]], .6)], [0,2.77,0]), WIN.filter(p => p[1] !== 5.6));
    await M('Curtains', 'linen #e9dfc9', [-1,1].map(k => times(4, i => cube(.075, 2.5, .04 + .03 * (i % 2), k * (.54 - .07 * i), .05, -.33))), WIN);
    room = cube(1.15, 2.6, .02, 0, 0, -.66); await M('Rooms', 'matte #1c1917', room, WIN); await M('Lit rooms', 'glow #ad8250', at(room, [0,0,.02]), WIN.filter((p, i) => rnd(i) < .4));
    await turn('House');
   Judge: deep in stone frames, some lit.
3. Roof:
    slates = [], ridges = [], cores = [];
    roof = (x, z, w, d, k, hip) => { const run = Math.min(w, d) / 2, [lo, hi] = [0, run].map(s => rect(w - 2 * s, s * hip - d / 2, d - 2 * s * hip).map(([u, v]) => [x + u, 9.29 + k * s, z + v])); cores.push(loft([lo, hi])); ridges.push(pipe([hi[0], hi[2]], .09), lo.map((p, i) => pipe([p, hi[i]], .07)));
      for (const [a, b] of [[1,0], [-1,0], [0,1], [0,-1]].slice(0, 2 + 2 * hip)) for (let q = .1; q < run; q += .2) { const l = (a ? d : w) - 2 * q * hip, n = Math.ceil(l / .3), s = l / n - .008, o = (a ? w : d) / 2 - q; slates.push(...times(n, j => { const u = ((j + .5) / n - .5) * l; return [x + a * o + b * b * u, 9.31 + k * q, z + b * o + a * a * u, [47 * k * b, 0, -47 * k * a], a ? [.27,1,s] : [s,1,.27], `hsl(0,0%,${60 + 38 * rnd(q * 71 + j)}%)`]; })); } };
    roof(0, 0, 26.4, 11.76, .56, 1); for (const x of [-11.3,11.3]) roof(x, 0, 4.36, 12.96, .56, 1); roof(0, 1.5, 11.4, 15, .42, 0);
    await put('House/Roof', 'matte #2e3136', cores); await M('Slates', 'rock #6b6d73 .7', box(1, .018, 1, 0), slates); await put('House/Ridges', lead, ridges);
    await M('Dormers', lead, [cube(1.5, 3.2, 2.4, 0, -.4, -1.43), at(plate([[-1.04,2.92], [-1.04,3.04], [0,3.68], [1.04,3.04], [1.04,2.92]], 2.9), [0,0,-1.2])], WIN.filter(p => p[1] > 9));
    CH = [-9.7,-4.2,4.2,9.7].map(x => [x, 10.6, 0]); await M('Chimneys', brick, cube(1.8, 3.4, 1), CH); await M('Caps', stone, [[2,2.5], [2.2,3.3]].map(([w, y]) => cube(w, .13, w - .8, 0, y)), CH);
    await M('Pots', 'rock #b0664a .5', [-.55,0,.55].map(x => at(turned([[.17,0], [.13,.5], [.18,.6], [.1,.6], [.1,.4]]), [x, 3.42, 0])), CH);
    await turn('House', {pitch: 25});
   Judge: rows of slates on every slope, eight dormers.
4. Columns, gables:
    await M('Columns', stone, [cube(1, .16, 1), turned([[.49,.16], [.49,.26], [.42,.3], [.46,.42], [.38,.44]]), loft(times(9, i => circle(.38 - .001 * i * i, 120).map(([x, z], j) => { const r = 1 - .08 * abs(sin(j * .62832)); return [r * x, .42 + i * .78, r * z]; }))), turned([[.33,6.6], [.37,6.66], [.42,6.92]]), cube(.94, .14, .94, 0, 7.06), [-1,1].map(k => [at(turned([[.19,-.4], [.13,0], [.19,.4]]), [k * .37, 6.86, 0], [90,0,0]), [-.41,.41].map(z => pipe(times(34, i => { const r = .19 - .005 * i; return [k * (.37 + r * sin(i * .4)), 6.86 + r * cos(i * .4), z]; }), .028))])], [-4.7,-1.65,1.65,4.7].map(x => [x, .9, 8.95]));
    ENDS = [[0,9.29,9.4], [0,9.29,-6.4,180]];
    await M('Gables', stone, [at(plate([[-5.5,0], [5.5,0], [0,2.3]], .3, {holes: [circle(.43).map(([x, y]) => [x, y + .92])]}), [0,0,-.2]), plate([[-5.8,0], [-5.8,.18], [0,2.62], [5.8,.18], [5.8,0], [0,2.42]], .9), at(plate(circle(.62), .2, {holes: [circle(.43)]}), [0,.92,0]), cube(.04, .9, .06, 0, .47), cube(.9, .04, .06, 0, .9), times(38, i => cube(.13, .14, .45, (i - 18.5) * .24, 2.13 - .1 * abs(i - 18.5), .15))], ENDS);
    await turn('House');
   Judge: columns clear of the wall, gables on top.
5. Terrace, door:
    await put('House/Terrace', stone, [cube(29, .9, 4.7, 0, 0, 7.4), cube(8, .9, 1.4, 0, 0, -7.1), [[9.75,1], [-7.8,-1]].map(([z, k]) => [times(5, i => cube(7, .75 - .15 * i, .36, 0, 0, z + k * (.18 + .36 * i))), [-3.85,3.85].map(x => [cube(.7, 1.1, 2.1, x, 0, z + k * 1.05), at(turned(curve([[.22,0], [.08,.14], [.32,.5], [.3,.7], [.38,.8], [0,.7]])), [x, 1.1, z + k * 1.7])])]), four((k, m) => [cube(8.6, .12, .3, k * 10, 1.275 + .375 * m, 9.5), cube(.45, 1, .45, k * (10 + 4.3 * m), .9, 9.5)])]);
    await M('Balusters', stone, turned([[.09,0], [.05,.08], [.1,.24], [.05,.5], [.08,.63]], {sides: 16}), [-6,6].flatMap(x => times(36, i => [x * (1 + .038 * i), 1.02, 9.5])));
    DOORS = [[0,.9,6.4], [0,.9,-6.4,180]], fan = circle(.85, 32).slice(0, 16).map(([x, y]) => [x, y + 2.6]);
    await M('Portals', stone, [plate(rect(2.7, -.1, 4), .5, {edge: .02, holes: [[[-.85,0], [.85,0], ...fan]]}), cube(3, .14, .7, 0, 3.8, .1)], DOORS);
    await M('Doors', 'glossy-plastic #1c3a30', [cube(1.7, 2.6, .06, 0, 0, -.1), cube(.04, 2.5, .1, 0, 0, -.09), [-1,1].map(k => [[[.15,.6], [.9,.7], [1.75,.6]].map(([y, h]) => cube(.58, h, .1, k * .42, y, -.07)), [1.96,2.4].map(y => cube(.26, .06, .4, k * 1.6, y, .3))])], DOORS);
    await M('Lamps', 'glow #ffc882', [at(plate(fan, .02), [0,0,-.14]), [-1.6,1.6].map(x => cube(.2, .4, .2, x, 2, .35))], DOORS);
    await M('Fan bars', white, fan.filter((p, i) => i % 3 < 1).map(([x, y]) => pipe([[0,2.6,-.1], [x, y, -.1]], .016)), DOORS);
    await M('Handles', 'gold', [-.12,.12].map(x => at(ball(.05), [x, 1.15, .02])), DOORS);
    await turn('House');
   Judge: door and steps on both sides, a stone rail.
6. Garden:
    await stage({ground: 'grass #738252', sun: [-60,23]});
    MID = {at: [0,0,24]};
    await put('Garden/Drive', 'gravel #b9ab94', [at(turned([[9,0], [9,.04]]), MID.at), cube(34, .05, 4, 0, 0, 13.6), cube(6, .03, 60, 0, 0, 60)]);
    await put('Garden/Fountain', stone, [turned([[2.7,0], [2.85,.6], [2.4,.6], [2.4,.1]], {hollow: true}), turned([[.5,0], [.2,1], [1.15,1.5], [.2,1.4], [.12,2], [.5,2.25], [0,2.2]])], MID);
    await put('Garden/Water', 'glossy-plastic #44595c', turned([[2.5,0], [2.5,.42]]), MID);
    await put('Garden/Hedges', 'hedge #55703a', [at(turned([[3.7,0], [4.3,0], [4.3,.6], [3.7,.6]], {hollow: true}), MID.at), [-1,1].map(k => [cube(9.6, .8, .7, k * 9.6, 0, 10.9), times(4, i => at(turned(i % 2 ? [[.7,0], [.62,.5], [0,2.4]] : curve([[.5,0], [.85,.7], [.6,1.4], [0,1.65]])), [k * (6 + 2.6 * i), 0, 17]))])]);
    for (const [i, [x, z, h, t]] of [[-23,3,17,'linden'], [27,-9,19,'oak'], [-31,-22,17,'oak'], [15,-26,17,'linden']].entries()) await tree('Garden/Tree ' + i, t, {height: h, at: [x, 0, z], seed: i, color: '#6f8244'});
    await look();
   Judge: gravel round a fountain, no tree before the house.
7. Sides:
    check(); await look('House');
   Judge: the back is finished too.
8. Picture:
    await shot(0, {eye: [11,1.7,38], aim: [0,5.7,6], lens: 34}); await look();
   Judge: the whole front in low sun.
</mansion>

<building>
Flats over a bakery, 18 x 13 m, 25.4 m high, front to +z. kits: form, nature, wild, tree, house.
1. Walls:
    clear(); G = 4.2, H = G + 16;
    brick = 'brick #8f5a44', stone = 'concrete #cdc3b2', zinc = 'rough-metal #5d6163', dark = 'plastic #1a1c1e', pane = {color: '#0c1114', transparent: true, opacity: 0.3, roughness: 0.02, ior: 2};
    go = (s, u, y, v, o = (s % 2 ? 9 : 6.5) + v) => [[u, y, o], [o, y, -u], [-u, y, -o], [-o, y, u]][s]; b = (s, u, y, v, w, h, d) => [...(s % 2 ? [d, h, w] : [w, h, d]), ...go(s, u, y, v)];
    A = (l, ...q) => l.push(b(...q)); P = async (g, ...l) => { for (const [n, m, s] of l) await blocks(g + n, m, s); };
    rim = ([, u, y, w, h]) => [[u - w / 2, y], [u + w / 2, y], [u + w / 2, y + h], [u - w / 2, y + h]];
    WIN = [[0, -6.7, 0.5, 3.7, 2.75], [0, -2.5, 0.5, 3.6, 2.75], [0, 5.7, 0.5, 5.2, 2.75], [3, 3.7, 0.5, 4.2, 2.75], [2, 0, 0.1, 1.8, 2.4], ...times(4, s => [s, 0, H + 0.1, s % 2 ? 8.6 : 13.6, 3, -2.2])];
    times(5, (f, y = G + f * 3.2 + 0.1, k = f % 2) => { times(12, i => WIN.push([i / 3 | 0, [-7.3, -4.6, -1.9, -4, 0, 4, -7, 0, 7, -4, 0, 4][i], y + 0.4, i > 1 && i % 3 === 1 ? 0.9 : 1.5, 2.35])); WIN.push([0, k ? 7.7 : 3.7, y + 0.4, 1.3, 2.35], [2, -3.7, y, 1.5, 2.75], [2, 3.7, y, 1.5, 2.75], [0, k ? 4.5 : 6.9, y, 2.8, 2.75], [0, 1, y, 2.8, 2.75, -1.1]); });
    await put('House/Walls', brick, [[[0, -4.7, 8.6], [0, 5.7, 6.6], [1, 0, 12.2], [2, 0, 18], [3, 0, 12.2]].map(([s, u, w]) => at(plate(rim([s, u, 0, w, H + 0.6]), 0.4, {edge: 0, holes: WIN.filter(q => q[0] === s && !q[5] && Math.abs(q[1] - u) < w / 2).map(rim)}), go(s, 0, 0, -0.2), [0, s * 90, 0])), [-0.6, 2.6].map(u => at(box(0.4, H + 0.6, 0.7, 0), [u, 0, 5.75]))]);
    await turn('House');
   Judge: openings on all sides, a gap for the glass strip.
2. Windows:
    fr = [], gl = [], si = [], cu = [];
    await many('House/Rooms', new THREE.MeshBasicMaterial(), box(1, 1, 1, 0), times(720, (i, j = i % 5, n = i / 5 | 0, s = n % 4, q = n >> 2, f = q / 6 | 0, r = rnd(s * 9 + (n >> 3) * 3.7), e = s % 2 ? 1.3 : 2.2) => [...go(s, (q % 6 - 2.5) * e + (j && rnd(i) - 0.5), G + f * 3.2 + (j > 2 ? 1.4 : 0), (j ? -2.4 : -2.6) - (f > 4 ? 2 : 0)), s * 90, j ? [0.5, j > 2 ? 0.5 : 1.6, 0.1] : [e, 3, 0.1], `hsl(${28+12*r},65%,${(r<.4?.1:.7+r/3)*[82,12,50,25,70][j]}%)`]));
    WIN.forEach(([s, u, y, w, h, v = 0], i) => { z = v ? v - 0.06 : -0.3, n = w * 0.8 + 0.5 | 0, r = rnd(i * 1.7), up = y > G; for (const q of w === 1.5 ? [0, 0.36, 1] : times(n + 1, i => i / n)) A(fr, s, u + (q - 0.5) * (w - 0.07), y, z, 0.07, h, 0.09); for (const q of [0, h - 0.08, up ? 0 : h - 0.75]) A(fr, s, u, y + q, z, w, 0.08, 0.09); A(gl, s, u, y, z, w, h, 0.02); if (!v) { A(si, s, u, y - 0.06, -0.11, w + 0.12, 0.06, 0.34); A(si, s, u, y + h, 0, w + 0.3, 0.22, 0.04); }
      if (up && r < 0.8) for (const k of r < 0.2 ? [1] : [1, -1]) cu.push([...go(s, u + k * w * (0.37 - 0.1 * r), y, z - 0.2), s * 90, [w * (0.26 + 0.2 * r), h, 1], ['#fff', '#9aa', '#c96'][i % 3]]); });
    await P('House/', ['Frames', dark, fr], ['Glass', pane, gl], ['Sills', stone, si]);
    await many('House/Curtains', 'linen #fff', bar(times(41, i => [i / 40 - 0.5, 0.5, 0.04 * Math.sin(i)]), [0.012, 1]), cu, {smooth: 80});
    await turn('House');
   Judge: panes deep in the wall, some rooms dark.
3. Bakery:
    await P('House/', ['Shop wood', 'oak', [[17.2, 0.1, 5, 0, 0.05, 3.7], [5.6, 1, 0.7, -4.8, 0.15, 3.4], [2.8, 4.1, 0.2, 1, 0, 5.2], [1.1, 2.35, 0.2, 0.7, 0.1, 5.29], ...times(6, i => [6, 0.05, 0.4, i % 2 ? 5.7 : -4.8, 1 + (i >> 1) * 0.5, 1.7])]], ['Shop walls', 'plaster #edc', [[17.2, 3.9, 0.1, 0, 0, 1.45], [17.2, 0.1, 5, 0, 3.6, 3.7], [3, 3.6, 3.8, 1, 0, 3.2]]], ['Canopy', dark, [[3.6, 0.16, 2, 1, 3.1, 7.05], [1.3, 2.5, 0.1, 0.7, 0.1, 5.32]]]);
    await many('House/Lamps', 'glow #fda', turned([[0.2, 0], [0.22, 0.05], [0.01, 0.25], [0.01, 1.1]]), [-7, -5, -3, 4, 5.5, 7].map(x => [x, 2.5, 4.9]));
    await many('House/Bread', 'plastic #d95', new THREE.SphereGeometry(0.13, 12, 8), times(120, i => [(i % 2 ? 3 : -7.5) + i % 40 * 0.135, 1.12 + i % 3 * 0.5, 1.75, i * 50, [1, 0.6, 1.3]]));
    await many('House/Tables', dark, turned([[0.2, 0], [0.03, 0.03], [0.03, 0.72], [0.35, 0.73], [0.35, 0.75]]), [-7.2, -3.6, -1.7, 4.4, 6.9].map(x => [x, 0.15, 5.4]));
    await many('House/Awning', 'linen #fff', [at(box(0.4, 0.03, 1.55, 0), [0, 2.95, 7.2], [24, 0, 0]), at(box(0.4, 0.22, 0.02, 0), [0, 2.43, 7.9])], times(20, i => [i * 0.4 - 8.4, 0, 0, 0, 1, i % 2 ? '#254' : '#fed']));
    await text('House/Sign', 'plastic #fed', 'BAKERY', {size: 0.45, at: [-4.6, 3.6, 6.54]});
    for (const x of [-5, 5.7]) add('House/Light ' + x, new THREE.PointLight('#ffc27a', 30), [x, 2.4, 4.8]).castShadow = 0;
    await turn('House/Awning', {pitch: 2});
   Judge: bread and lamps inside, the awning on the wall.
4. Balconies:
    sl = [[17.2, 0.12, 12.2, 0, H - 0.02, 0]], ch = [], ra = [], gl = [], POT = [];
    times(6, (f, y = G + f * 3.2) => { A(sl, 0, 1, y - 0.1, -0.6, 2.8, 0.18, 1.2); A(gl, 0, 1, y + 0.1, -0.1, 2.8, 0.95, 0.02); A(ra, 0, 1, y + 1.05, -0.1, 2.8, 0.05, 0.06); if (f < 5) for (const [s, u, w] of [[0, f % 2 ? 4.5 : 6.9, 3.7], [2, -3.7, 3], [2, 3.7, 3]]) { e = w / 2 - 0.02; A(sl, s, u, y - 0.08, 0.7, w, 0.15, 1.4); A(ra, s, u, y + 1.05, 1.35, w, 0.04, 0.05); for (const k of [e, -e]) A(ra, s, u + k, y + 1.05, 0.68, 0.05, 0.04, 1.36); times(w * 10, i => A(ra, s, u + i / 10 - e, y, 1.35, 0.014, 1.06, 0.014)); times(27, i => A(ra, s, u + (i % 2 ? e : -e), y, 0.05 + i * 0.048, 0.014, 1.06, 0.014));
      if (!s) { POT.push([u + 1.2, y + 0.4, 7.5], [u - 1.3, y + 0.4, 7.4]); A(ch, 0, u, y + 0.07, 0.6, 0.5, 0.42, 0.5); A(ch, 0, u - 0.23, y + 0.5, 0.6, 0.04, 0.45, 0.5); } } });
    await P('House/', ['Slabs', stone, sl], ['Chairs', 'oak', ch], ['Railings', dark, ra], ['Glass rails', pane, gl]);
    await many('House/Pots', 'matte #853', turned([[0.16, -0.33], [0.22, 0.05]]), POT);
    await turn('House');
   Judge: thin bars, chairs, pots; two rows behind.
5. Roof:
    X = [-7, -3.5, 3.6, 7], T = H + 3.1, cap = (s, u, w) => b(s, u, H + 0.6, -0.2, w, 0.06, 0.52);
    await P('House/', ['Metal', zinc, [cap(0, -4.75, 8.8), cap(0, 5.75, 6.8), cap(2, 0, 18.1), cap(1, 0, 12.2), cap(3, 0, 12.2), [14.8, 0.28, 9.8, 0, T, 0], [3.2, 2.1, 2.8, -2, T, -1], ...times(5, i => [0.25, 0.9, 0.25, 1 + i * 0.6, T, 1]), ...times(4, i => b(i & 2, i % 2 * 17.6 - 8.8, 0, 0.05, 0.09, H, 0.1))]], ['Planters', 'rough-metal #853', X.map(x => [2.2, 0.6, 0.6, x, H + 0.1, 5.6])]);
    await many('House/Plants', 'matte #684', times(24, i => at(new THREE.ConeGeometry(0.025, 0.7, 3), [0, 0.2, 0], [0, i * 137, 40 * rnd(i)])), [...POT, ...times(32, i => [X[i >> 3] - 0.95 + i % 8 * 0.27, H + 0.7, 5.6])].map((p, i) => [...p, i * 50, 0.8 + 0.6 * rnd(i)]));
    for (const x of [-7, 7]) await tree('House/Tree ' + x, 'birch', {height: 2.8, at: [x, H + 0.6, 5.6]});
    await turn('House/Planters', {pitch: 25});
   Judge: metal on the parapets, grass, trees.
6. Street:
    await stage({light: 'evening', ground: 'asphalt', y: -0.15, sun: [-62, 13]});
    L = [-14.5, 11]; await P('Street/', ['Pavement', 'slabs #bba', [[110, 0.15, 40, 0, -0.15, -7.7], [110, 0.15, 8, 0, -0.15, 25]]], ['Kerb', stone, [[110, 0.17, 0.25, 0, -0.16, 12.4]]], ['Lines', 'plaster #ddd', times(24, i => i < 8 ? [3.4, 0.01, 0.5, -17.5, -0.15, 13.2 + i] : [2, 0.01, 0.12, i * 4 - 45, -0.15, 17.6])], ['Iron', dark, [...L.map(x => [1.5, 0.02, 1.5, x + 1.5, 0, 10.4]), [1.6, 0.42, 0.3, 5, 0, 10.9]]], ['Bench', 'oak', times(3, i => [2, 0.05, 0.15, 5, 0.42, 10.7 + i * 0.18])], ['Lamps', 'glow #fda', L.map(x => [0.14, 0.05, 0.6, x, 6.12, 13.2])]);
    await put('Street/Poles', dark, [L.map(x => pipe([[x, 0, 11.8], [x, 6.2, 11.8], [x, 6.2, 13.4]], 0.06)), row(4, [1, 0, 0], pipe([[-6, 0, 11.2], [-6, 0.85, 11.2], [-6, 0.85, 10.5], [-6, 0, 10.5]], 0.03))]);
    for (const x of L) await tree('Street/Tree ' + x, 'linden', {height: 7, at: [x + 1.5, 0, 10.4]});
    for (const k of [-1, 0, 1]) await building({name: 'Block ' + k, at: [k * 23, k ? -1 : -34], size: [k ? 18 : 60, 12], storeys: k + 5, wall: k < 0 ? 'plaster #dca' : 'brick #ba9', bays: [6, 3]});
    await turn('House');
   Judge: neighbours, zebra, lamps, trees, bench.
7. Cars:
    await car('Car 1', {color: '#822', at: [2.8, -0.15, 13.6]}); await car('Car 2', {color: '#246', at: [8.4, -0.15, 13.6]});
    await turn(['Car 1', 'Car 2']);
   Judge: smooth body, dark glass, wheels on the road.
8. All sides:
    check(); await look('House', ['front', 'top', 'iso', 'isoBack']);
   Judge: no side is empty.
9. The picture:
    await shot(0, {eye: [-9, 1.8, 34], aim: [0.6, 10.6, 4], lens: 26}); await look();
   Judge: the whole house, a warm shop, its name to be read.
</building>

<camp>
A camp at night: a lit canvas tent, 2.6 x 1.9, 1.35 high, and a big fire. kits: form, nature, wild, tree.
1. Tent cloths:
    clear(); CLOTH = '#c9ab74'; INNER = '#e6d8b8'; TRIM = '#8d683a'; LAMP = [0, 0.88, 0.3]; F = [1.7, 0, 3.4]; ({sin, cos, exp, hypot, atan2, abs, PI, min, max} = Math);
    shine = new THREE.DataTexture(new Uint8Array(times(16384, i => 255 / (1 + (hypot((i >> 2) % 64 - 32, (i >> 8) - 32) / 9) ** 2))), 64, 64); shine.magFilter = 1006; shine.repeat.set(0.33, 0.19); shine.offset.set(0.4, 0.21); shine.needsUpdate = true;
    lit = (color, k) => ({word: 'cotton', color, emissive: '#ff8a35', emissiveIntensity: k, emissiveMap: shine});
    layer = (f, n, m, a = 0, b = 1, c = -1, d = 1, l = 0) => at(loft(times(n + 1, i => [0, 1].flatMap(k => times(m + 1, j => f(a + (b - a) * i / n, c + (d - c) * (k ? m - j : j) / m, l - 0.004 * k).map((v, q) => q === 1 ? v * 1.7 : v))))), [0, 0, 0], [0, 0, 0], [1, 1 / 1.7, 1]);
    roof = (W, H, low, L, arc) => (u, v, l = 0) => { const w = abs(v), q = sin(PI * w), s = sin(PI * u), e = w * (1 - arc * abs(sin(3 * PI * u)) * w ** 3); l += q * (0.02 * noise(u * 7, v * 5, 3) - 0.06 * s);
      for (const k of [0, 1, 2, 3]) { const x = (u - k / 3) * L, h = 1.6 - 1.6 * w, r = hypot(x, h), t = k < 2 ? 0.06 : 0.94; l += 0.035 * q * exp(-(((u - t - (k / 3 - t) * w) / 0.045) ** 2)) + 0.009 * sin(13 * atan2(x, h) + k) * exp(-r / 0.3) * min(1, r * 12); }
      return [(v < 0 ? -1 : 1) * (W * e + 0.8 * l * min(1, w * 9)), (H - 0.05 * s) * (1 - e) + low * e + 0.6 * l, (u - 0.5) * L * (1 - 0.04 * q)]; };
    fly = roof(0.95, 1.35, 0.1, 2.6, 0.055); hut = roof(0.78, 1.22, 0.02, 2.2, 0); wall = (p, q) => (a, b) => lerp(p(a), q(a), (b + 1) / 2);
    await put('Tent/Fly', lit(CLOTH, 0.8), layer(fly, 120, 90));
    await put('Tent/Inner', lit(INNER, 0.9), [layer(hut, 80, 60), layer(wall(a => hut(0, -a), a => hut(0, a)), 40, 30)]);
    await turn('Tent');
   Judge: the ridge sags, folds run up from the pegs, air between the cloths.
2. Poles, seams, ropes:
    feet = [0, 1, 2, 3].flatMap(k => [-1, 1].map(s => [k / 3, s]));
    pegs = [...feet.map(([u, s]) => [fly(u, s * 0.97), [s * 1.3, 0.05, (u - 0.5) * 3.1]]), ...[-1, 1].flatMap(s => [-1, 1].map(e => [[0, 1.37, e * 1.15], [s * 0.8, 0.05, e * 2.45]]))];
    await put('Tent/Seams', lit(TRIM, 0.1), [[0, 1, -0.05, 0.05], [0, 1, -1, -0.965], [0, 1, 0.965, 1], ...[0, 0.33, 0.66, 0.986].map(u => [u, u + 0.014, -1, 1])].map(v => layer(fly, ...(v[1] < 1 ? [2, 90] : [120, 4]), ...v, 0.006)));
    await put('Tent/Patches', 'leather #6e4a2a 0.3', feet.map(([u, s]) => layer(fly, 12, 12, u * 0.93, u * 0.93 + 0.07, s * 0.88, s, 0.011)));
    await put('Tent/Poles', 'oak #a87f4e 0.5', [[-1.15, 1.15].map(z => pipe([[0, 0, z], [0, 1.5, z]], [0.024, 0.01])), pegs.map(([a, b]) => pipe([lerp(a, b, 0.6), lerp(a, b, 0.7)], 0.01))]);
    await put('Tent/Ropes', 'matte #e9dfc6', pegs.map(l => pipe(l, 0.004)));
    await put('Tent/Pegs', 'steel', [pegs.map(([a, b]) => at(pipe([[-0.07, -0.13, 0], [0.04, 0.06, 0], [0.01, 0.08, 0]], 0.006), b, [0, atan2(a[2] - b[2], b[0] - a[0]) * 57.3, 0])), feet.map(([u, s]) => at(new THREE.TorusGeometry(0.012, 0.004), fly(u, s * 0.96, 0.014), [0, s * 90, 0]))]);
    await turn('Tent');
   Judge: ropes reach the pegs, no seam sinks in.
3. Door, beds, lantern:
    edge = (s, t) => [s * (0.06 + 0.56 * t), 1.12 - 1.06 * t, 1.09]; ties = [0.25, 0.55, 0.85]; beds = [-0.35, 0.35];
    roll = s => loft(times(60, i => times(40, j => { const t = 0.03 + 0.016 * i, a = j * PI / 20, [x, y, z] = edge(s, t), k = (0.03 + 0.022 * t) * (1 + 0.12 * sin(3 * a + 9 * t)) * (1 - 0.4 * ties.reduce((n, u) => n + exp(-(((t - u) * 33) ** 2)), exp(-i / 2))); return [x + k * cos(a) - s * 0.02, y + 0.4 * s * k * cos(a), z + 0.02 + k * sin(a)]; })));
    await put('Tent/Door', lit(INNER, 0.7), [-1, 1].map(s => [roll(s), layer(wall(a => edge(s, a), a => hut(1, s * a)), 30, 4)]));
    await put('Tent/Ties', 'matte #7a5632', [-1, 1].flatMap(s => ties.map(t => at([pipe(circle(0.027 + 0.012 * t, 20).map(([x, z]) => [x, 0.4 * s * x, z]), 0.005, {closed: true}), pipe(curve([[-0.03, -0.07, 0.04], [0, 0, 0.04], [0.045, 0.02, 0.045], [0.04, -0.01, 0.05], [-0.045, 0.02, 0.045], [-0.04, -0.01, 0.05], [0, 0, 0.04], [0.02, -0.08, 0.04]]), 0.0035)], lerp(edge(s, t), [0, 0, 1.75], 0.03)))));
    await put('Tent/Floor', 'matte #38443a', at(box(1.54, 0.015, 2.5), [0, 0, 0.17]));
    await put('Tent/Mats', 'waffle #55636b', beds.map(x => at(box(0.58, 0.06, 1.95), [x, 0.02, -0.05])));
    for (const i of [0, 1]) await put('Tent/Bag ' + i, 'cotton 0.2 ' + ['#8f3d24', '#3f5f74'][i], loft(times(99, k => times(48, j => { const t = k / 98, a = j * PI / 24; return [beds[i] + (0.26 - 0.08 * t * t) * cos(a), 0.08 + max(0, (0.09 + 0.03 * abs(sin(t * 35)) + 0.03 * noise(cos(a) * 3, t * 9, i)) * (0.35 + sin(a))), 0.6 - 1.56 * t]; }))));
    await put('Tent/Pillows', 'linen #e9e2d2', beds.map((x, i) => at(pillow([0.46, 0.16, 0.32], {seed: i + 2}), [x, 0.15, 0.76], [8, 9 * i, 0])));
    await put('Tent/Lantern', 'steel', at([turned([[0.05, -0.09], [0.04, -0.05]]), turned([[0.045, 0.05], [0.012, 0.1]]), pipe([[0, 0.1, 0], [0, 0.25, 0]], 0.003)], LAMP));
    await put('Tent/Globe', 'glow #ffc070', at(ball(0.036, 1.5), LAMP)); add('Tent/Light', new THREE.PointLight('#ffb060', 2.5), LAMP);
    await turn('Tent');
   Judge: flaps tied, no bed in the cloth.
4. The fireplace:
    await put('Fire/Ash', 'sand #4a433d', at(lump(0.62), F, [0, 0, 0], [1.1, 0.1, 1.1]));
    await put('Fire/Stones', 'rock 1.5', times(13, i => at(at(lump(0.17 + 0.06 * rnd(i), {seed: i, rough: 0.3}), [0.7, 0.07, 0], [0, 99 * i, 0], [1.1, 0.75, 0.9]), F, [0, i * 27.7, 0])));
    await put('Fire/Logs', 'bark #2a211b', times(7, i => at(pipe([[0.5, 0.08, 0], [-0.13, 0.3 + 0.03 * i, 0]], 0.045 + 0.025 * rnd(i)), F, [0, i * 51, 0])));
    await many('Fire/Embers', 'glow #ff4d12', lump(0.03, {detail: 2}), times(160, i => [F[0] - 0.42 + 0.84 * rnd(i), 0.06, F[2] - 0.42 + 0.84 * rnd(i + 0.4), 0, 0.5 + rnd(i)]));
    await put('Fire/Kettle', 'glossy-plastic #1d4668', at([turned(curve([[0.1, 0], [0.11, 0.03], [0.1, 0.12], [0.065, 0.18], [0.012, 0.21], [0.018, 0.23], [0, 0.235]])), pipe([[-0.08, 0.05, 0], [-0.19, 0.19, 0]], [0.024, 0.012]), pipe([[0.095, 0.05, 0], [0.2, 0.11, 0], [0.07, 0.16, 0]], 0.009)], [F[0] - 0.62, 0.18, F[2] + 0.36], [0, 40, 0]));
    await turn('Fire');
   Judge: no two stones alike.
5. Benches, axe, wood:
    log = (r, L, c = 1) => loft(times(24, i => times(36, j => { const a = j * PI / 18, k = r * (1 + 0.1 * noise(cos(a), sin(a), i / 5)); return [(i / 23 - 0.5) * L, min(c * r, k * sin(a)), k * cos(a)]; })));
    seats = f => [[1.9, 1.75, 4], [3.4, 3.4, 75]].map(([x, z, t]) => at(f, [x, 0.29, z], [0, t, 0])); block = f => at(f, [-0.6, 0.21, 3.6], [0, 0, 90]); axe = f => at(f, [-0.6, 0.51, 3.6], [0, 200, -112]);
    await put('Camp/Bark', 'bark', [seats([log(0.19, 1.6, 0.6), [-0.5, 0.5].map(x => at(log(0.1, 0.55), [x, -0.2, 0], [0, 90, 0]))]), block(log(0.22, 0.42))]);
    await put('Camp/Wood', 'oak #b98f5c 0.6', [seats(log(0.18, 1.61, 0.68)), block(log(0.205, 0.43))]);
    await many('Camp/Split', 'oak #c39a66', plate([[0, 0], [0.1, 0], [0.08, 0.06], [0.06, 0.08], [0, 0.1]], 0.36, {edge: 0.004}), times(15, i => [-1.6 + 0.3 * rnd(i), 0.02 + 0.075 * (i / 5 | 0), 3 + 0.17 * (i % 5), [0, 80 + 30 * rnd(i + 0.2), 90 * i]]));
    await put('Camp/Axe', 'steel', axe(loft([[-0.05, 0.03, 0.018], [0.08, 0.045, 0.006], [0.12, 0.062, 0.001]].map(([x, h, t]) => [[x, -h, -t], [x, h, -t], [x, h, t], [x, -h, t]]))));
    await put('Camp/Handle', 'walnut #9a6a3c', axe(bar(curve([[-0.015, 0.05, 0], [0, -0.35, 0], [-0.03, -0.62, 0]]), [0.02, 0.036], {up: [1, 0, 0]})));
    await put('Camp/Mugs', 'glossy-plastic #e8e6dc', [1.5, 2.3].map(x => at([turned([[0, 0], [0.04, 0], [0.042, 0.085], [0.038, 0.085], [0.036, 0.005], [0, 0.005]], {hollow: true, edge: 0}), at(new THREE.TorusGeometry(0.026, 0.005), [0.055, 0.044, 0])], [x, 0.412, 1.73])));
    await turn('Camp');
   Judge: clean wood on top, the axe in the block.
6. Night, forest:
    await stage({light: 'night', ground: 'sand #4b4030', sun: [205, 26], bright: 3}); editor.scene.environmentIntensity = 2; await stars();
    await put('Moon', 'glow #f6f1dc', ball(52), {at: [-1600, 640, -3450]});
    for (const [x, z, h] of [[-6.5, -5, 7], [-1.6, -8, 8], [1.8, -6, 7], [5, -7.5, 10], [8, -4, 8], [-3.2, -3, 1.3], [3, -3.6, 1.6], [5.6, -0.5, 1.2]]) await tree('Wood/Tree ' + x, h > 2 ? 'conifer' : 'bush', {height: h, at: [x, 0, z]});
    await shot('Tent', {from: [0.3, 0.1, 1], fill: 0.4, lens: 35}); await look();
   Judge: dark, but each tree has a cool rim.
7. Flames, grass, ferns:
    leaf = times(29, i => [(i % 2 ? 0.03 : 0.15) * sin(0.5 + i / 11), i / 40]); frond = warp(plate([...leaf, [0, 0.75], ...leaf.map(([x, y]) => [-x, y]).reverse()], 0.003, {edge: 0}), ([x, y, z]) => [x, 0.45 * sin(2.4 * y), y + z], 2);
    await many('Wood/Ferns', 'matte #4f7a35', around(9, frond), times(14, i => [8 * rnd(i) - 4, 0, -2.1 - 2 * rnd(i + 0.4), 99 * i, 0.6 + 0.5 * rnd(i)]));
    for (const [x, z, w] of [[0, 6.5, 6], [-3.6, 5.2, 5], [4.8, 5.8, 5], [-4, 0.5, 4], [5.5, 1.2, 3]]) await grass({name: 'Wood/Grass ' + x, at: [x, 0, z], size: [w, 3], n: 3000, seed: x, color: '#5a7038'});
    for (const i of [1, 2]) await fire({name: 'Flame ' + i, at: F, size: [1.2 / i, 2.8 - 0.6 * i, 1.2 / i], light: i < 2 && 16, bright: 2, seed: i + 1});
    await look();
   Judge: dense fire, warm light.
8. Four sides:
    check(); await look(['Tent', 'Fire', 'Camp']);
   Judge: finished from every side.
9. The picture:
    await shot(null, {eye: [1.8, 1.2, 8.4], aim: [0.9, 0.9, 1.5], lens: 35}); await look();
   Judge: it could be a photo.
</camp>
</templates>
</3d_Threejs_houses>