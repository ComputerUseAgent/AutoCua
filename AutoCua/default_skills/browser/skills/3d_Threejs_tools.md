<3d_Threejs_tools>
This belongs to the skill 3d_Threejs.md and is always needed with it. Load 3d_Threejs.md too, its <start> and its <image_judgement> come first.

<shapes>
`await put(name, material, shapes, {smooth, at})` puts ONE object into the scene, made of one shape or of a list of them. 'Rocket/Fins' is the part "Fins" of the group "Rocket"; the same name again replaces it. smooth: 35 by itself, edges stay edges; 60 for bodies, 180 for all that is soft or round. at: [x, y, z] moves it all.
Out of base, always there:
1. `turned([[radius, y], ...], {edge, seams, hollow, sides})`: everything round, a line from its foot to its top turned about the upright axis: hull, foot, cup, column, lamp. edge: how round its corners are. seams: [3.4, 6.4], fine grooves at these heights. hollow: true: the line goes once round the cross-section of a ring or a wall (tyre, rim, cup).
2. `curve([[x, y], ...])`: the same points with a smooth line through them, for `turned`, `plate`, `pipe` and `bar`; also with [x, y, z].
3. `plate([[x, y], ...], thickness, {round, edge, holes})`: a flat piece cut along an outline that you see from the front: fin, door, window. Half of its thickness lies before z 0, half behind. round: its corners. edge: how far its rim is bevelled, a fifth of the thickness by itself, 0 for a piece that cuts. holes: [[[x, y], ...], ...], each 0.02 or more away from the rim. A wall with windows is a plate too: brick runs on in metres and also covers the sides of the openings.
4. `box(width, height, depth, round)`: stands on its underside, its middle at 0. round: 0 for walls.
5. `ball(r, squash)`: its centre at 0. 0.5 is half as high.
6. `pipe([[x, y, z], ...], r, {bend, closed, sides})`: tube, cable, leg, rail, ring. bend: the radius of its corners, 4 times r by itself, 0 for the points of a smooth `curve`. r: [0.05, 0.02] gets thinner from its start to its end. A ring: `pipe(circle(0.5).map(([x, z]) => [x, 0, z]), 0.05, {closed: true})`.
7. `skin(line, y1, y2, {wide, turn, lift})`: a thin layer over a `turned` body: stripe, hatch. wide: degrees of the circle. turn: where its middle is, 0 the front, 90 the right. lift: how far it stands out, 0.02 by itself.
8. `circle(r, n)`: an outline, n = 6 is a hexagon, `circle(1, 32).slice(0, 16)` an arch. `fillet(outline, radius)`: the same outline with round corners. `grow(outline, 0.02)`: moved outwards.
9. `loft([ring, ring, ...], {closed})`: a skin over cross-sections of your own, each a list of [x, y, z] with the same number of points. The walls of a house over its ground plan: `loft([0, 7].map(y => plan.map(([x, z]) => [x, y, z])))`. Cloth after a formula: each ring is a thin strip, the points of its upper side one way, those of its lower side back.
10. What three.js itself has is a shape too: `new THREE.TorusKnotGeometry(1, 0.3, 200, 32)`. See <own_code>.
Out of the form kit:
11. `body([[x, bottom, top, width, square], ...], {deck, band, belt})`: a long body from cross-sections along x: plane, boat, fish. square: 2 is an ellipse, 4 nearly a box. deck: true is a boat hull, flat on top. A stripe is a `put` of its own with the same cross-sections: band: [x1, x2] goes round the body between these two x, belt: [0.6, 0.7] runs along both sides, 0 is the bottom, 1 the top.
12. `await many(name, material, shapes, [[x, y, z, turn, size, colour], ...])`: the same shape hundreds of times as one light object: rivets, planks, tiles, pebbles, flowers, windows. turn also as [tilt, turn, roll], as in `at`; size also as [x, y, z], it stretches the picture on the shape too. colour is multiplied with that of the material, so the material is then white ('linen #fff'); 'hsl(30, 20%, 45%)' goes too.
13. Machine parts: `bolt(d, length, {head: 'hex' | 'socket' | 'pan', thread, pitch})` with a real thread, the underside of its head at y 0; `nut(d)`, `washer(d)`, `gear(teeth, r, thickness, {hole, spokes})`, `spring(r, wire, height, turns)`, `truss(height, width, {bays, bar})`, a lattice tower or arm; `bolts(n, radius, size)`: a ring of small bolt heads.
14. `warp(shape, ([x, y, z]) => [x, y, z], levels)`: moves every point by your own rule: bend, twist, dent. levels: 2 or 3 cuts it finer first.
15. `await text(name, material, 'ARES 7', {size, depth, at: [x, y, z], turn, wrap})`: letters to the front, on their underside. turn: 90, or [tilt, turn, roll] on a slope. wrap: 2.1 lays them round a body of this radius, `at` is then its axis.
16. `await cut('Rocket/Hull', shapes)` takes these closed shapes out of it (hole, socket, notch). So a door or a window gets into a thick, round or sloping wall. Only set against it, the wall swallows it where it is wider, mostly at the foot. First the niche, then the door in it, then a close look. Here the wall is 3.9 from its middle at the foot, the niche goes from 4.5 to 2.9:
    arch = [[-0.65, 0], [0.65, 0], ...circle(0.65, 32).slice(0, 17).map(([x, y]) => [x, y + 1.6])];
    await cut('Mill/Tower', at(plate(arch, 1.6, {edge: 0}), [0, 0, 3.7])); await put('Mill/Door', 'boards #6b4a2f', at(plate(arch, 0.1, {edge: 0}), [0, 0, 3.25])); await turn('Mill/Door');
17. `bar(line, [width, height], {up, round, closed, taper})`: a flat bar along a line: arm, strip, rail, gutter. up: where its upper side looks, [0, 1, 0] by itself; height goes along up, width across it. An upright bar has its width along x. taper: 0.6 gets narrower to its end. `both(shape)`: this shape and its mirror image on the other side (z).
Place and repeat: `at(shape, [x, y, z], [tilt, turn, roll], scale)` moves a shape, the angles in degrees, roll first. tilt 15 leans its top to the front, -15 to the back, -90 lays a plate flat, its y then goes to the back. turn 90 turns its front to the right. roll -90 lays an upright thing down to the right. The pattern of the material turns with it. `around(4, shape, 45)`: 4 copies in a circle, the first at 45 degrees. `row(8, [0, 2.4, 0], shape)`: 8 copies, each one step further. `times(5, i => ...)`: a list of 5. `rnd(i)`: a number from 0 to 1, always the same for the same i. `lerp(a, b, t)`: the point between two points. `noise(x, y, z)` (nature kit): from 0 to 1 and smooth, for moss, dents and folds. `size('Rocket')`: {lo, hi, mid, dim}, each a list [x, y, z], to put one thing exactly on another: `size('Rocket').hi[1]` is its top. `clear('Lamp/Brace')` takes a part away, `clear()` empties the whole scene.
</shapes>

<materials>
1. A word with a colour: 'glossy-plastic #c4212b'. The words: matte, plastic, glossy-plastic (toys, rockets, solid paint), car-paint (metallic, for cars), ceramic, rubber (black), glass (tint it: 'glass #9fd3c7'), frosted-glass, metal (mirror), brushed-metal, steel, rough-metal (cast), gold, copper, carbon, and glow #ffb04a, which shines in this colour, flat and without shadow: a lit window by day is a darker 'glow #ad8250'.
2. A word for a real surface, drawn sharp in metres. A colour behind it takes the place of its own: 'brick #d8cfc0'. A number behind it is how many metres its picture covers, small things need a small one: 'oak 0.6', 'marble #202124 0.8'.
    - Wood: wood (old planks), oak (light, fine), walnut (red-brown), boards (a floor), reeded (fluted), siding (boards on a wall), slats, bark, birch.
    - Cloth: linen, cotton, denim, waffle, corduroy, jersey, knit, teddy (fluffy), fleece, terry, gingham, check, tweed, rug. Leather: leather, quilted.
    - Stone: marble, terrazzo, stone (a rubble wall), rock, concrete, plaster, brick, slabs, cobbles, gravel, asphalt. Roofs: tiles, thatch. Others: wicker, tread (of a tyre).
    - Ground: grass, sand, snow, leaves, hedge.
3. Free: {word: 'linen', color: '#a03020', tile: 0.3, roughness: 0.9} changes a word, {color: '#e8c860', roughness: 0.9, metalness: 0} is one of your own, every setting of MeshPhysicalMaterial goes. A ready three.js material goes too. 'glass' bends the light and is for a few pieces only; the windows of a house: {color: '#0c1114', transparent: true, opacity: 0.3, roughness: 0.02, ior: 2}, the tinted glass of a car: {color: '#0b1114', transparent: true, opacity: 0.45, roughness: 0.03}. Cloth lit from inside: {word: 'cotton', color: '#c9ab74', emissive: '#ff8a35', emissiveIntensity: 0.8}.
4. A picture of your own, repeated every 1.2 m: `map(await draw(1024, 1024, 'void main() { gl_FragColor = vec4(vec3(.6, .5, .4) * (.5 + F(p, 9.)), 1.); }'), 1 / 1.2, true)` as `map` of a material. p goes from 0 to 1; F is cloudy noise, N fine noise, S smoothstep. It lies on the shape in metres from the zero point it had before `at` moved it: on a side along x (or z) and y, on what looks up along x and z. material.userData.long = 1 lets it run along each piece, as grain in wood.
</materials>

<stage>
1. `await stage({light, ground, sea, y, sun, bright, mist, mirror, photo})`: light, sky and ground. `turn` calls it by itself with the studio when there is no ground yet. What goes below y 0 (a boat, y 0 is its waterline) needs a lower floor first: `await stage({light: 'studio', y: -1.2})`.
    - light: 'studio' (a light grey photo studio, for one thing on its own), 'showroom' (dark, long lamps, a polished floor that mirrors: cars, watches, bottles), 'day' (blue sky, meadow), 'evening' (warm, a low sun, in the picture when `shot` looks from about [0.6, 0.06, 1]), 'night' (dark blue, for lamps, fire, stars).
    - ground: a material, 'grass' without it, in the studio a round floor in the grey room ('boards' for furniture). y: how high the ground lies. sea: 'calm' | 'lake' | 'tropical' | 'breezy' | 'openSea' | 'storm' puts water at y instead; calm, lake and tropical mirror what stands in them.
    - sun: [40, 12], the side it comes from (0 in front of the scene, 90 on the right, 180 behind) and how high it stands in degrees. bright: 0.7 is less light, 1.4 more, 3 for a night in which one sees the trees. mist: ['#cdd5d2', 12, 48], this colour from 12 m on, nothing is seen behind 48 m. mirror: 0.5 makes any floor polished or wet, 0 is none.
    - photo: what the things mirror, a real photo each: 'monochrome_studio_02', 'quarry_01' (clear day), 'venice_sunset', 'pedestrian_overpass' (golden evening), 'spruit_sunrise' (meadow), 'moonless_golf' (night). Each light has the right one by itself, with water around it is the sky (a photo of your own then colours the water too, 'openSea' shows it least).
    - A moon: `put('Moon', 'glow #f6f1dc', ball(52), {at: [-1600, 640, -3450]})`, with sun: [205, 26] its light comes from there.
2. `await shot('Rocket', {from: [0.6, 0.1, 1], fill: 0.88, lens: 45, blur: 0})`: the camera "Hero view", placed so that the thing fills this share of the picture. from: where it stands, seen from the thing: right, up, to the front. A flat thing wants more height (0.4), a tower less (0.06). lens: 28 wide for a scene, 45 for a thing, 85 for a face or a car. blur: 0.004 makes what is far behind a little soft, as a real camera does; 0.01 for a small thing. `shot(null, {eye: [x, y, z], aim: [x, y, z]})` places it by hand.
3. `await look()`: the picture this camera takes, over the whole window. It is made of up to 96 passes: soft shadows, dark corners, sharp edges. `await look('Rocket')`: four sides in one picture; `look('Rocket', ['back', 'top'])`: only these (front, back, left, right, top, bottom, iso, isoBack). What drives to +x shows its flank in 'front', its nose in 'right', its tail in 'left'.
4. `check()`: counts the objects and names those that touch nothing.
5. A lamp that lights the scene, the same name again replaces it: `add('Lamp light', new THREE.PointLight('#ffd08a', 60), [0, 3, 0])`; 60 for a street lamp, 1200 for a lighthouse. A lamp with a direction: `new THREE.SpotLight('#ffffff', 400, 0, 0.5, 0.6)`. Many small ones: `add(...).castShadow = false`, else the picture takes long.
</stage>

<templates>
Things that were built with these numbers and looked right. Every numbered block is ONE component and ONE call: put it between `return await three(async () => {` and `})`, judge its picture, turn it with `ground_drag`, judge again, put it right, and only then send the next block. Change what the request wants different before you send it. "kits:" says what must be there besides base, light, stage and camera. More templates stand in the files for vehicles, houses and nature.

<rocket>
21 m high. kits: form.
1. The hull with its red nose, alone:
    clear();
    white = 'glossy-plastic #f1f1ec', red = 'glossy-plastic #c4212b', dark = 'glossy-plastic #1b1d22';
    HULL = curve([[0, 20], [0.45, 19], [1.35, 16.2], [2.05, 12], [2.1, 8], [1.6, 3.4], [1.3, 2.4]]), rad = y => HULL.find(q => q[1] <= y)[0];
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
    await many('Rocket/Rivets', 'steel', at(ball(0.035, 0.5), [0, 0, 0], [90, 0, 0]), [3.4, 6.4, 9.8, 13.2].flatMap(y => times(60, i => [rad(y) * Math.sin(i * Math.PI / 30), y + 0.14, rad(y) * Math.cos(i * Math.PI / 30), i * 6])));
    await turn(['Rocket/Engine', 'Rocket/Feet'], {pitch: 3});
   Judge: a bell under the hull, open below, free of the ground; the rings lie round the hull without a gap, a row of small rivets above each seam.
4. Two rows of windows:
    windows = s => [12.6, 10.4].map(y => around(3, at(s, [0, y, rad(y) - 0.06], [90, 0, 0])));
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

<parts>
Machine parts: bolt, nut, washer, socket bolt, gears, bearing, spring, pipe with a wheel. Here 1 stands for about 5 cm. kits: form.
1. Bolts and nuts, their threads are really cut:
    clear();
    await put('Parts/Bolt', 'steel', at(bolt(0.5, 2.6), [-2.6, 2.6, 0.4])); await put('Parts/Socket bolt', 'rough-metal', at(bolt(0.42, 1.7, {head: 'socket'}), [-3.7, 1.7, 0.9]));
    await put('Parts/Nut', 'brushed-metal', at(nut(0.5), [-1.75, 0, 1.3])); await put('Parts/Washer', 'steel', at(washer(0.5), [-2.75, 0, 1.9]));
    await turn('Parts', {pitch: 30});
   Judge: a thread on both bolts and in the nut, a six-sided head with bevelled corners, a round one with a hole.
2. Gears and a ball bearing:
    await put('Parts/Gear', 'copper', at(gear(20, 1, 0.34, {hole: 0.2, spokes: 5}), [-0.7, 0, -1]));
    await put('Parts/Small gear', 'brushed-metal', at(gear(12, 0.62, 0.34, {hole: 0.14, deep: 0.11}), [0.83, 0, -1], [0, 15, 0]));
    await put('Parts/Bearing rings', 'metal', [turned([[0.65, 0], [0.8, 0], [0.8, 0.4], [0.65, 0.4], [0.7, 0.2]], {hollow: true, edge: 0.015}), turned([[0.3, 0], [0.5, 0], [0.45, 0.2], [0.5, 0.4], [0.3, 0.4]], {hollow: true, edge: 0.015})], {at: [-0.2, 0, 1.5]});
    await put('Parts/Bearing balls', 'metal', around(10, at(ball(0.12), [0.575, 0.2, 0])), {at: [-0.2, 0, 1.5]});
    await turn(['Parts/Gear', 'Parts/Small gear', 'Parts/Bearing rings'], {pitch: 40});
   Judge from above: the teeth of the two gears reach into each other, ten balls run between two rings.
3. A spring, and a pipe with flanges and a wheel:
    await put('Parts/Spring', 'steel', spring(0.42, 0.06, 1.8), {at: [2.1, 0, 1.2]});
    flange = [turned([[0.62, 0], [0.62, 0.14], [0.32, 0.14], [0.32, 0.3]]), at(bolts(8, 0.48, 0.12), [0, 0.14, 0])];
    await put('Parts/Pipe', 'glossy-plastic #2f7d5b', [flange, pipe([[0, 0, 0], [0, 1.7, 0], [1.5, 1.7, 0]], 0.28, {bend: 0.6}), at(flange, [1.6, 1.7, 0], [0, 0, 90])], {at: [3.2, 0, 0]});
    await put('Parts/Wheel', 'glossy-plastic #c9252d', at([pipe(circle(0.5, 40).map(([x, z]) => [x, 0, z]), 0.05, {closed: true}), around(5, pipe([[0, 0, 0], [0.5, 0, 0]], 0.03)), turned([[0.1, -0.3], [0.1, 0.05]])], [0.75, 0.42, 0]), {at: [3.2, 1.86, 0]});
    await turn(['Parts/Spring', 'Parts/Pipe', 'Parts/Wheel']);
   Judge: eight even coils, eight bolts in each flange, the wheel sits on a stem on the pipe.
4. The whole thing from four sides: `await check(); await look('Parts')`
   Judge: every part stands on the ground, none in another one.
5. The picture for the person: `await shot('Parts', {from: [0.15, 0.55, 1]}); await look()`
   Judge: no part hides another one.
</parts>
</templates>

<fix>
What you see in the picture, and what you change:
1. It looks like a toy, plain and empty: every large area gets something of the next smaller size. Seams (`turned` with seams, `panel` with a gap), a stripe (`skin`, `body` with band), a hatch with its frame, rims round the windows, bolts round the rims, handles, a name.
2. Too perfect, dead: nothing real is quite regular. `rnd(i)` for size and angle, another seed for each stone and pillow, things lean by 3 to 15 degrees; fabric gets dents and folds (chop, sag, `drape`).
3. A gap, or something in the air: let the parts go 1 to 5 % into each other, and lay a ring, a collar or a foot over the joint.
4. Thin as paper: more thickness. An arm or a leg in reality is thicker than one thinks.
5. The outline is wrong: `look('Car', ['front'])` shows the plain side view. Move one point of the line, or give `curve` one more point where it goes wrong.
6. A dent or a wave in a shiny skin: one point of the `shell` is out of line with the same point of the rows beside it. Fewer points are smoother than many.
7. Dark spikes or a crumpled corner: the rounding is larger than the piece, smaller `round` or `edge`.
8. Corners on something round: `{smooth: 180}` for `put`, more `sides`.
9. Two faces flicker, or a pattern of rays: they lie in the same place. Move one by 0.01 to 0.03, let a flat thing stand on the ground and not end in it.
10. The pattern is too big or a grey mush: a smaller or a larger number behind the material ('oak 0.6').
11. Letters sink in: on a round body `wrap` with its radius, on a flat one z further out by 0.02.
12. All of one colour, nothing stands out: one part in the second colour, one in metal, dark lines between them.
13. A flat metal face is black: it mirrors the dark side of the studio. 'rough-metal #8fa3b5' stays light, and by 'day' every metal does. A flat glossy face that turns white (coffee like milk) mirrors the lamp: take 'matte'.
14. Washed out or dark: `stage` again with the same light, ground, sea and y, and bright: 0.7 (less light) or 1.4 (more), at night 3. Flat: 'day' or 'evening' instead of 'studio', or sun: [70, 15], low from the side.
15. Small in the picture: `shot` with fill 1, or name only the main thing. Its best side is hidden: another `from`. The thing behind it is as sharp as the thing itself: blur 0.004.
</fix>

<own_code>
The kits are plain three.js, and everything of three.js 188 can stand beside them. `THREE` is the core only, without add-ons (no RoundedBoxGeometry, no GLTFLoader), and nothing can be loaded from another site.
1. A geometry of its own is a shape like all others, so `at`, `row`, `around`, `put` and `cut` take it: `await put('Site/Knot', 'gold', new THREE.TorusKnotGeometry(1, 0.3, 200, 32), {smooth: 180})`. From your own points: `new THREE.LatheGeometry(...)`, `new THREE.TubeGeometry(new THREE.CatmullRomCurve3([...]), 100, 0.1)`, `new THREE.ExtrudeGeometry(new THREE.Shape([...]), {...})`, or a BufferGeometry with `setAttribute('position', ...)`.
2. A material of its own goes where a word goes: `new THREE.MeshPhysicalMaterial({color: '#7a1020', roughness: 0.3, clearcoat: 1, sheen: 1})`. `await paint('oak #b08050')` gives the ready material behind a word, to change it first: `const m = await paint('linen'); m.sheen = 1; await put('Chair/Seat', m, ...)`. A picture you draw yourself: a canvas, `new THREE.CanvasTexture(canvas)`, with `colorSpace = THREE.SRGBColorSpace`.
3. `add('Site/Thing', object, [x, y, z])` puts any three.js object into the scene (Mesh, Group, InstancedMesh, Points, a light) and makes it part of the editor. Give a mesh `castShadow = receiveShadow = true` first. Do not use `editor.scene.add`: the editor and the pictures would not know it.
4. `part('Rocket/Fins')` is the THREE object itself: `part('Rocket').rotation.y = 0.5` turns the whole group (do that last: `trace`, `panel` and `hole` work where a thing stands now), `part('Rocket/Fins').material.color.set('#1b4a8a')`. Then `await turn('Rocket')`.
5. Something that moves, when the person asks for it: `editor.addScript(part('Mill/Sails'), {name: 'Turn', source: 'function update(event) { this.rotation.z = event.time / 1000; }'})`. It turns about the middle of its own foot, so build it round that point. `click` the tab "PROJECT", then "PLAY", judge it, `click` "STOP" before you build on. In that source only `this`, `scene`, `camera` and `event` are known, no tool of the kits.
</own_code>

<render>
The picture of `look()` is the render: up to 96 passes with a moving sun and sky, so soft shadows, dark corners, mirrors and sharp edges are in it. More of it:
1. Larger or closer: `shot` nearer with fill 1, lens: 85, or `shot(null, {eye, aim})`, then `look()` again.
2. Leave "SOLID" as it is, in the picture and in "Render" > "Image". "REALISTIC" there knows no trees, no smoke, no grass and no sky, the picture turns black.
3. A file: "File" > "Export" > "GLB" downloads the scene for other programs, only when the person asks for a file. Smoke, fire and the sky are not in it.
</render>

<by_hand>
For one thing the person wants moved or changed in a scene of their own:
1. By script, exact: `const o = part('Rocket'); o.position.x += 2; o.rotation.y = 0.5; o.scale.setScalar(1.2); await turn('Rocket')`. A name that stands deeper in the list: `editor.scene.getObjectByName('Left wheel')`. A colour: `part('Rocket/Fins').material.color.set('#1b4a8a')`.
2. What is there: `return editor.scene.children.map(o => o.name + ' (' + o.type + ')').join(', ')`, without `three(...)` round it.
3. By [id]: `click` "Close picture", then its row in the list at the right, tab "SCENE", then `input` with "enter": true into Position, Rotation (in degrees) or Scale, each has three boxes: x, y, z.
4. With the mouse: `click` "Close picture", `click` its row, then `ground_drag` from the tip of one of its arrows (red x, green y, blue z): it moves along this arrow only.
</by_hand>
</3d_Threejs_tools>