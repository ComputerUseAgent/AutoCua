<3d_Threejs_nature>
This belongs to the skill 3d_Threejs.md: trees, grass, mountains, clouds, smoke, fire, rocks, animals, cloth and pillows. It does not work alone: load 3d_Threejs.md and 3d_Threejs_tools.md too, the <start> and the <image_judgement> there come first. <nature>
Pillows, cloth, sails, animals, rocks (1 to 5): the nature kit. Smoke, fire, clouds, mountains, stars, blades of grass (6 to 8): the wild kit, it needs nature too. Trees (9): the tree kit. They stand in 3d_Threejs_kits.md, for the case that the answer "ready, kits here: ..." does not name them.
1. `pillow([width, loft, depth], {chop, seed})` and `cushion([width, height, depth], {seed, sag, chop})` are shapes for `put`, with {smooth: 180}. They lie flat with their middle at 0: on a seat that ends at y 0.3 a cushion 0.2 high goes to y 0.4; `at(pillow(...), [x, y, z], [66, 0, 12])` leans one back and rolls it a little, its top must touch what is behind it; `at(at(pillow(...), [0, 0, 0], [66, 0, 6]), [x, y, z], [0, -50, 0])` leans it first and then turns it to the side. chop is the dent from above (0 to 0.5), sag how far a seat is sat in. Another seed for each: no two real pillows are alike.
2. `await drape(name, material, [width, depth], over, {at, turn, thick})`: a cloth of this size falls from `at`, its middle, and stays as it lands; width goes along x, depth along z, turn in degrees. over: the name of one simple closed thing (a ball, a box), or a list of helper shapes a little larger than what lies under it, they go away again. For an arm or a rail take a solid box from the floor to its top. at: a hand above what lies under it; what is taller (the back of a chair) must be outside its width and depth. Too short: a larger size. It slides off: move `at` over the middle.
3. `sheet([[x, y, z], ...], belly, {waves, thick})`: a thin cloth between three or four corners, a shape for `put` with {smooth: 180}: sail, flag, tent, curtain, leaf. The corners go round against the clock. belly: how far its middle bulges to the front, less than 0 lets it hang. waves: 0.06 is a flag in the wind, its first and its last corner are on the pole.
4. `await soft(name, material, shapes, {detail, melt})`: balls and pipes that overlap become one smooth skin: animals, people in toy style, clay. melt: 6 by itself, more is softer.
5. `lump(r, {rough, seed, detail})`: a stone, a shape for `put` with {smooth: 50}; flat and large it is an island or a bank.
6. `await smoke({name, at, size: [16, 6, 12], rise, thick, shade, color, seed})`: at is the middle of its foot. rise: 0.5 rolls over the ground, 3 goes up, 12 is steam. thick: 9 hides what is behind it, 1 is a veil. Dark smoke: color '#6b6b6b'. `await fire({name, at, size: [1.1, 1.9, 1.1], light: 12, bright, seed})` burns and lights the scene; two in one place with another seed are a dense fire. down: true is the flame of an engine, `at` is then its nozzle. `await cloud(name, [x, y, z], [60, 14, 26])`, one to three in a sky, 60 m up or more.
7. `await mountain({name, at, size: 260, height: 74, seed, snow: 0.4})`: size is how wide it is, at least 120 m behind the scene (z -150). Another seed is another mountain. snow: 0.95 is none. `stars()` for the night, `stars(5000)` for more.
8. `await grass({name, at, size: [16, 16], height: 0.13, n: 9000, color, seed})`: real blades, they keep clear of the box around every part that stands there, so none grow on a roof or in a pot. Near the camera only, further off the ground 'grass' does it.
9. `await tree('Wood/Tree 1', 'conifer', {height: 8, at: [4, 0, -6], seed})`: linden, maple, oak, birch, conifer, palm, bush. Another seed is another tree. A conifer is half as wide as it is high. Seen from less than 10 m the leaves look like paper, so keep them behind or beside the thing.
</nature>

<templates>
Things that were built with these numbers and looked right. Every numbered block is ONE component and ONE call: put it between `return await three(async () => {` and `})`, judge its picture, turn it with `ground_drag`, judge again, put it right, and only then send the next block. Change what the request wants different before you send it. "kits:" says what must be there besides base, light, stage and camera.

<launch>
A pad with a tower for the rocket above, start with smoke and fire in front of mountains. kits: form, nature, wild.
1. The pad under the rocket:
    PAD = [[9, 0], [9, -0.5], [10.2, -0.5], [10.2, -1.2]], stripe = skin(PAD, -1.05, -0.62, {wide: 7.5, lift: 0.03}), rust = 'metal #b5341f';
    await stage({light: 'day', y: -1.2});
    await put('Site/Pad', 'concrete', turned(PAD, {edge: 0.05})); await put('Site/Apron', 'slabs', turned([[26, -1.3], [26, -1.12]]));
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
    lamps = s => [[7.6, 6.2, 235], [-3.4, 8.8, 160], [9.4, -3, 285]].map(([x, z, a]) => at(s, [x, 0, z], [0, a, 0]));
    await put('Site/Floodlights', 'plastic #2a2d33', lamps([pipe([[0, -1.2, 0], [0, 4.6, 0]], 0.09), at(box(1.5, 0.9, 0.3), [0, 4.3, 0], [-14, 0, 0])]));
    await put('Site/Lamp faces', 'glow #fff3d6', lamps(at(box(1.3, 0.7, 0.04), [0, 4.42, 0.14], [-14, 0, 0])));
    await turn(['Rocket', 'Site/Pad'], {yaw: 200});
   Judge: three lamps, their bright faces look at the rocket.
4. Mountains behind, and the camera:
    await mountain({name: 'Mountain', at: [-30, -1.5, -170], size: 260, height: 74}); await mountain({name: 'Ridge', at: [120, -1.5, -190], size: 220, height: 52, seed: 8});
    await shot(['Rocket', 'Site/Tower', 'Site/Pad'], {from: [0.42, -0.12, 1], lens: 40, fill: 0.98}); await look();
   Judge: the rocket stands free before the sky, the mountain beside it and not out of its top.
5. Lift-off, fire and smoke:
    part('Rocket').position.y = 5; await fire({name: 'Flame', at: [0, 5.35, 0], size: [3.4, 6, 3.4], down: true, light: 160});
    await smoke({name: 'Smoke', at: [0, 0.05, 0], size: [34, 7, 22]}); await shot(['Rocket', 'Site/Tower', 'Site/Pad'], {from: [0.42, -0.12, 1], lens: 40, fill: 0.98}); await look();
   Judge: the flame comes out of the engine as wide as its nozzle and goes down into the smoke, the smoke wells out to all sides, the name and the windows stay free. The rocket still stands on the pad in your scene: part('Rocket').position.y = 0 puts it back.
</launch>

<lake>
A mountain lake. The camera stands still in a landscape, so here it comes with the first component, and each block ends with its picture. kits: nature, wild, tree.
1. Water, mountains and the camera:
    clear(); await stage({light: 'day', sea: 'lake'});
    await mountain({name: 'Peak', at: [-20, -0.8, -190], size: 300, height: 95}); await mountain({name: 'Ridge', at: [150, -0.8, -230], size: 260, height: 70, seed: 8}); await mountain({name: 'Hill', at: [-150, -0.8, -130], size: 200, height: 42, seed: 11, snow: 0.95});
    await shot(0, {eye: [1, 2.6, 22], aim: [6, 12, -60], lens: 28}); await look();
   Judge: one high peak and lower ones beside it, snow above, rock, then grass, the water level before them.
2. The bank with its stones:
    await put('Shore/Bank', 'grass', [at(lump(9, {seed: 3, rough: 0.5}), [17, -1.2, 0], [0, 40, 0], [1.5, 0.3, 1]), at(lump(8, {seed: 5, rough: 0.5}), [-20, -1.3, 6], [0, 10, 0], [1.4, 0.28, 1])], {smooth: 180});
    await put('Shore/Rocks', 'rock', times(26, i => { const left = i % 2, a = rnd(i) * 6.28, s = 0.35 + 1.1 * rnd(i + 0.8) ** 2; return at(lump(s, {seed: i, rough: 0.5, detail: 4}), [(left ? -20 : 17) + (left ? 11 : 13) * Math.cos(a), -0.1, (left ? 6 : 0) + 9 * Math.sin(a)], [40 * rnd(i + 0.1), 360 * rnd(i + 0.2), 0], [1.2, 0.8, 1]); }), {smooth: 50});
    await look();
3. Trees and a jetty:
    for (const [i, [x, z]] of [[13, -2], [17, -4], [21, -1], [16, 2], [24, -4], [-19, 3], [-24, 5], [-16, 7]].entries()) await tree('Wood/Tree ' + i, i % 4 === 3 ? 'birch' : 'conifer', {height: 7 + 5 * rnd(i), at: [x, 0.7, z]});
    await put('Jetty', 'wood', at([row(22, [0, 0, -0.47], at(box(2, 0.08, 0.42, 0.02), [0, 0.55, 0])), [-0.9, 0.9].flatMap(x => [0, -3.3, -6.6, -9.8].map(z => pipe([[x, -2, z], [x, 1.15, z]], 0.09)))], [-3.5, 0, 14], [0, 8, 0]));
    await look();
   Judge: the trees stand on the bank, not on the water, they leave the peak free; the jetty stands on its posts.
4. Clouds round the peak: `await cloud('Cloud 1', [38, 24, -95], [60, 14, 26]); await cloud('Cloud 2', [-62, 17, -85], [54, 12, 24]); await look()`
   Judge: soft edges, they hide a part of the mountain and not the peak.
</lake>

<lighthouse>
On rocks in the sea, the sun going down. In a landscape light and water come first. kits: nature.
1. The rocks in the water:
    clear(); await stage({light: 'evening', sea: 'breezy', y: -0.6});
    await put('Island/Rocks', 'rock 5', [at(lump(9, {rough: 0.5, detail: 6}), [0, -4.6, 0], [0, 0, 0], [1.25, 0.62, 1]), times(16, i => { const a = i * 0.39 + rnd(i) * 0.3, r = 9 + 3 * rnd(i + 0.3); return at(lump(1 + 1.6 * rnd(i + 0.7), {rough: 0.6, seed: i, detail: 4}), [r * 1.15 * Math.cos(a), -0.5 + 0.6 * rnd(i + 0.1), r * Math.sin(a)], [rnd(i) * 90, rnd(i) * 360, 0]); })], {smooth: 50});
    await turn('Island');
   Judge: a flat rock in the middle to build on, stones of different sizes round it, all of them wet at their foot.
2. The tower:
    WALL = curve([[3, 0], [2.5, 3], [2.05, 8], [1.75, 13]]);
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
    add('Lamp light', new THREE.PointLight('#ffd27a', 1200), [0, 14.8, 0]);
    await shot('Lighthouse', {from: [0.6, 0.06, 1], fill: 0.72, lens: 35}); await look();
   Judge: the sun stands beside the tower, not behind it, the light glows, the whole tower and its rocks are in the picture.
</lighthouse>

<boat>
A sailing boat, 6 m long, its nose to +x, y 0 is the waterline. kits: form, nature.
1. The hull with its stripes and the keel, on a lower floor, since the keel goes below y 0:
    clear(); await stage({light: 'studio', y: -1.15});
    white = 'glossy-plastic #f4efe4', red = 'glossy-plastic #c4352b', HULL = [[-3, 0, 0.74, 1.3, 2.3], [-1.6, -0.25, 0.68, 1.85, 2.3], [0, -0.38, 0.66, 2.05, 2.3], [1.5, -0.28, 0.74, 1.5, 2.3], [2.5, 0, 0.88, 0.6, 2.3], [3, 0.45, 0.98, 0.08, 2.3]];
    await put('Boat/Hull', white, body(HULL, {deck: true}), {smooth: 60});
    await put('Boat/Stripes', red, [[0.6, 0.7], [0.8, 0.9]].map(belt => body(HULL, {deck: true, belt})), {smooth: 60});
    await put('Boat/Keel', red, plate([[-0.7, -0.25], [-0.5, -1.1], [0.5, -1.1], [0.9, -0.25]], 0.1, {edge: 0.03}));
    await turn('Boat');
   Judge: slim, its nose pointed and a little higher, flat on top; two even stripes on both sides; the keel goes into the hull.
2. The deck, an opening with seats, the rail:
    well = at(box(1.7, 1.5, 1, 0), [-1.45, 0.28, 0]);
    await put('Boat/Deck', 'oak', body(HULL.map(([x, , top, w, q]) => [x * 0.985, top - 0.02, top + 0.02, w * 0.94, q]), {deck: true}));
    await cut('Boat/Hull', well); await cut('Boat/Deck', well);
    await put('Boat/Floor', 'oak', at(box(1.69, 0.04, 0.99, 0), [-1.45, 0.27, 0])); await put('Boat/Benches', 'walnut', [-0.36, 0.36].map(z => at(box(1.68, 0.2, 0.26, 0.02), [-1.45, 0.3, z])));
    await put('Boat/Coaming', 'walnut', at(plate([[-0.93, -0.58], [0.93, -0.58], [0.93, 0.58], [-0.93, 0.58]], 0.16, {holes: [[[-0.84, -0.49], [0.84, -0.49], [0.84, 0.49], [-0.84, 0.49]]]}), [-1.45, 0.74, 0], [-90, 0, 0]));
    await put('Boat/Rail', 'walnut', [[-1, 1].map(k => pipe(curve(HULL.map(([x, , top, w]) => [x, top + 0.03, k * (w / 2 - 0.02)])), 0.035)), pipe([[-3, 0.77, -0.63], [-3, 0.77, 0.63]], 0.035)]);
    await turn('Boat', {yaw: 30, pitch: 40});
   Judge from above: a wooden deck inside the rail, the seats lie deep in their opening, nothing sticks out of the hull.
3. The cabin:
    await put('Boat/Cabin', white, plate([[-0.53, 0.6], [1.5, 0.6], [1.2, 0.98], [-0.53, 1.06]], 1, {round: 0.08, edge: 0.05}));
    ports = s => [-0.15, 0.35, 0.85].flatMap(x => [1, -1].map(k => at(s, [x, 0.85, k * 0.49], [k * 90, 0, 0])));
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

<sofa>
An L-shaped sofa with cushions, pillows and a blanket, in a room. kits: nature.
1. The frame on its legs:
    clear();
    cord = 'corduroy', soft180 = {smooth: 180};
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
    await put('Sofa/Mustard pillow', 'waffle', at(pillow([0.45, 0.18, 0.45], {seed: 2, chop: 0.5}), [-0.66, 0.71, 0.14], [58, 0, -8]), soft180);
    await put('Sofa/Check pillow', 'check', at(pillow([0.48, 0.19, 0.48], {seed: 3}), [0.42, 0.74, 0.04], [66, 0, -14]), soft180);
    await put('Sofa/Long pillow', 'jersey', at(pillow([0.58, 0.16, 0.34], {seed: 5, chop: 0.2}), [0.9, 0.67, 0.08], [56, 0, 5]), soft180);
    await turn(['Sofa/Teddy pillow', 'Sofa/Mustard pillow'], {yaw: 10});
   Judge close up: they lean and stand on the seat, a dent from above, folds that run into the corners, a seam. Full like a balloon: more chop.
4. The rug, and on it a table with a bowl and a book:
    await put('Room/Rug', 'rug', at(box(3.3, 0.025, 2.2, 0.008), [-0.15, 0, 1.05]));
    await put('Room/Table', 'wood', at([at(turned([[0.42, 0], [0.42, 0.04]]), [0, 0.36, 0]), around(3, pipe([[0.15, 0.36, 0], [0.32, 0, 0]], 0.02))], [-0.62, 0.02, 1.2]));
    await put('Room/Bowl', 'ceramic #2f6f8f', at(turned([[0.05, 0], [0.13, 0.075], [0.122, 0.075], [0.045, 0.01]], {hollow: true, edge: 0.003}), [-0.5, 0.42, 1.12]));
    await put('Room/Book', 'matte #b65c43', at([box(0.26, 0.006, 0.18, 0.002), at(box(0.26, 0.006, 0.18, 0.002), [0, 0.04, 0]), at(box(0.01, 0.046, 0.18, 0.003), [-0.127, 0, 0])], [-0.78, 0.42, 1.25], [0, 24, 0])); await put('Room/Pages', 'matte #f1ead9', at(at(box(0.245, 0.034, 0.168, 0), [0, 0.006, 0]), [-0.78, 0.42, 1.25], [0, 24, 0]));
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
    await stage({light: 'studio', ground: 'boards'}); await shot(['Sofa', 'Room/Table', 'Room/Lamp', 'Room/Frame'], {from: [-0.32, 0.26, 1], fill: 0.98}); await look();
   Judge: the sofa stands before the wall, not in it; the picture hangs above the sofa.
7. The blanket, dropped over the long part (real cloth, it takes some seconds):
    await drape('Sofa/Blanket', 'teddy', [2, 1.3], [at(box(1.06, 0.53, 1.74, 0.05), [0.95, 0, 0.375]), at(box(0.24, 0.66, 0.97, 0.06), [1.36, 0, 0])], {at: [0.98, 0.68, 0.88], turn: 16});
    await check(); await look();
   Judge: it lies on the seat and hangs over the edge in folds, nothing of the sofa comes through.
</sofa>

<ball_and_blanket>
A blanket dropped over a ball, pillows beside it. The smallest example of cloth. kits: nature.
1. `clear(); await put('Soft/Ball', 'plastic #d97a5b', at(ball(0.4), [0, 0.4, 0])); await turn('Soft')`
2. `await drape('Soft/Blanket', 'linen', [1.25, 1.25], 'Soft/Ball', {at: [0.02, 0.86, 0.02], turn: 25}); await turn('Soft')`
   Judge: it lies close on the ball, hangs down in folds with free corners, the ball shows below.
3. `await put('Soft/Pillow', 'teddy', at(at(pillow([0.52, 0.2, 0.52]), [0, 0, 0], [66, 0, 6]), [-0.41, 0.26, 0.34], [0, -50, 0]), {smooth: 180}); await put('Soft/Pillow 2', 'waffle', at(pillow([0.46, 0.17, 0.46], {seed: 2, chop: 0.2}), [-1.05, 0.085, 0.5], [4, 30, 0]), {smooth: 180}); await turn('Soft')`
   Judge: the white pillow leans on the ball, it does not stand alone and does not go into it; the yellow one lies flat.
4. The whole thing from four sides: `await check(); await look('Soft')`
5. The picture for the person: `await shot('Soft', {from: [-0.1, 0.4, 1]}); await look()`
</ball_and_blanket>

<cup>
A cup of coffee with steam, flowers in a glass vase, books, on a round table top. kits: nature, wild.
1. The table top with the cup:
    clear();
    blue = 'ceramic #2f6f8f';
    await put('Table/Top', 'wood', turned([[0.42, -0.035], [0.42, 0]], {edge: 0.008}));
    await put('Table/Saucer', blue, turned([[0.03, 0], [0.05, 0.004], [0.085, 0.017], [0.083, 0.02], [0.05, 0.009], [0, 0.008]], {edge: 0.0015}));
    await put('Table/Cup', blue, at([turned(curve([[0.024, 0], [0.036, 0.012], [0.044, 0.04], [0.046, 0.065], [0.0435, 0.065], [0.041, 0.04], [0.033, 0.014], [0, 0.009]]), {edge: 0.001}), pipe([[0.042, 0.053, 0], [0.072, 0.055, 0], [0.07, 0.022, 0], [0.038, 0.02, 0]], 0.0045, {bend: 0.02})], [0, 0.008, 0], [0, -35, 0]));
    await put('Table/Coffee', 'matte #4a2614', at(turned([[0.0428, 0], [0.0428, 0.002]], {edge: 0.0005}), [0, 0.062, 0]));
    await put('Table/Spoon', 'metal', at([at(ball(0.014, 0.3), [0, 0, 0], [0, 0, 0], [1.5, 1, 1]), pipe([[0.018, 0.001, 0], [0.05, 0.006, 0], [0.12, 0.004, 0]], 0.0022)], [-0.03, 0.022, 0.066], [0, 12, 4]));
    await stage({light: 'studio', y: -0.035}); await turn(['Table/Cup', 'Table/Saucer'], {pitch: 25});
   Judge: a thin wall, coffee just under the rim, both ends of the handle in the cup, the spoon lies on the saucer.
2. The flowers:
    await put('Table/Vase', 'glass #9fd3c7', at(turned(curve([[0.045, 0], [0.075, 0.06], [0.06, 0.15], [0.03, 0.21], [0.04, 0.25]])), [-0.17, 0, -0.14]));
    stem = f => times(7, i => { const a = i * 0.9, r = 0.05 + 0.06 * rnd(i); return f([-0.17 + r * Math.cos(a), 0.36 + 0.08 * rnd(i + 0.4), -0.14 + r * Math.sin(a)], i); });
    await put('Table/Stems', 'matte #3f7a35', stem(p => pipe([[-0.17, 0.02, -0.14], [-0.17, 0.24, -0.14], p], 0.0025, {bend: 0.1})));
    await put('Table/Petals', 'matte #f2b632', stem((p, i) => at(around(9, at(ball(0.018, 0.25), [0.026, 0, 0], [0, 0, 14])), p, [25 - 50 * rnd(i), 0, 25 - 50 * rnd(i + 0.6)])));
    await put('Table/Hearts', 'matte #7a4a1d', stem(p => at(ball(0.012, 0.7), p)));
    await turn(['Table/Vase', 'Table/Petals']);
   Judge: every stem goes from the vase into a flower, the flowers look in different directions, at different heights.
3. Books, camera, and the steam last:
    await put('Table/Books', 'matte #a8493a', at(box(0.2, 0.028, 0.14, 0.003), [0.19, 0, -0.1], [0, 20, 0])); await put('Table/Pages', 'matte #f1ead9', at(box(0.194, 0.02, 0.137, 0), [0.193, 0.004, -0.097], [0, 20, 0])); await put('Table/Book 2', 'matte #2c4a52', at(box(0.18, 0.022, 0.13, 0.003), [0.19, 0.0285, -0.1], [0, 5, 0]));
    await smoke({name: 'Steam', at: [0, 0.064, 0], size: [0.12, 0.26, 0.12], rise: 12, thick: 1, shade: 0});
    await check(); await shot(['Table/Cup', 'Table/Vase', 'Table/Petals', 'Table/Books'], {from: [0.35, 0.36, 1], fill: 0.95}); await look();
   Judge: thin steam that you can see through; too thick: half of thick.
</cup>

<cat>
A sitting cat. Every animal goes like this: balls and pipes for body, head, legs, ears and tail, melted into one skin by `soft`. kits: nature.
1. The body in one piece:
    clear();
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
</templates>
</3d_Threejs_nature>