<3d_Threejs_vehicles>
This belongs to the skill 3d_Threejs.md: cars, vans, planes and whatever else has a smooth skin with doors, windows and gaps in it, wheels or wings. It does not work alone: load 3d_Threejs.md and 3d_Threejs_tools.md too, the <start> and the <image_judgement> there come first. <skin>
The tools of the panel kit, it needs form too. Both stand in 3d_Threejs_kits.md, for the case that the answer "ready, kits here: ..." does not name them.
1. `shell([[x, [[out, up, forward], ...], times], ...], {sharp, tight, k, mirror, inset})`: a skin over a net of points, smooth like the body of a real car. One row is one cross-section at this x, from the lower edge up to the middle of the roof, the last point has out 0; the other side is mirrored. All rows have the same number of points, point 3 of every row makes one line along the body (the shoulder), so keep it on the same feature. The skin runs a little inside its points, as a sheet over tent poles. forward moves one point along x. sharp: [3], a crisp edge along point 3; tight: [3], a narrow bend; sharp: [1, 2, 3, 4, 5, 6] is folded sheet metal. k: 7, how finely it is divided, 5 is enough with crisp edges. A row with times 3 makes a crisp edge across. To close the nose: the last row is the middle line of the front, every point with out 0, from the lip up to the edge of the bonnet; the row before it has the same x and up, with out 0.25. The tail the same way. An end that is not closed like this stays open (a mouth, a cockpit). Below it is closed when every row begins with out 0 (nose of a plane, flat floor), else open, as a car needs it for its wheel arches. inset: 0.02 is the same skin 2 cm further inside, in matte black behind the gaps; with many crisp edges make its net a little smaller instead (x * 0.985, out * 0.97). Light inside and black behind the gaps: put the inset skin in a light colour, cut the windows out of it, then `(await put('Car/Gaps', 'matte #0b0c0d', part('Car/Lining').geometry.clone(), {at: part('Car/Lining').position.toArray()})).renderOrder = 1`.
2. `await panel(name, material, 'Car/Body', outline, {from, gap, lift, deep, within})`: takes this piece out of the skin and makes it a part of its own with exactly the same curve: door, window, lamp, bonnet, grille. outline: [[x, y], ...] as seen from the side. from: 'z' both sides by itself, '+z' or '-z' one of them; '+x' the front and '-x' the tail, the outline is then [[z, y], ...]; '+y' from above, [[x, z], ...]. gap: 0.006 is the gap round a door. lift: -0.01 sinks it in, as glass. deep: how thick the piece and the cut edge in the body are, 0.012 by itself; dark: true makes this edge black instead of painted. within: [0.3, 1.2] takes only what lies this far from the middle, less than 0 for '-x', '-y' and '-z'; give it whenever something behind looks the same way. Only what looks towards you is taken: where the skin turns away (a window that leans inwards, a lamp on a wing, an engine cover) take it from '+y'. A piece can be cut out of a piece (glass out of its frame), and what comes later names the part that holds this place now ('Car/Doors'). keep: true copies the piece and leaves the body whole. Two doors side by side: 0.008 between their outlines, else the line looks dashed. A second colour on one body: the same piece from 'z' with within, from '+x' and from '-x', deep: 0, their edges meet exactly; a `bar` along the border covers it. `await hole('Car/Body', outline, {from, deep, within, dark})` only cuts: wheel arches, intakes.
3. `trace('Car/Body', line, {from: '+z', lift, closed, step})`: a line drawn on the skin, as points in space, for `pipe` and `bar`: chrome strip, seal, light strip, the lip of a wheel arch. A point beside the skin goes to the nearest place on it, so `trace('Car/Body', [[1.2, 0.8]])[0]` is the one point to set a lamp or a handle on. Draw the line before a hole is cut there, afterwards it jumps to the edge of the hole. step: a point every 3 cm by itself, 1 keeps only your own; 0.1 is one every 10 cm: `trace(...).map(p => at(ball(0.01), p))` is a row of lamps or rivets.
4. `wing([[x, y, z, chord, angle, lean], ...], {thick, camber})`: a wing from one end to the other, x is its front edge, the chord goes back from it. angle: more than 0 lifts the rear edge (a racing flap 10 to 30). lean: 90 stands upright, for tips that roll up. thick and camber are shares of the chord, camber -0.08 presses down (racing cars).
5. `await wheel(name, {at: [x, y, z], side, r, width, rim, spokes, split, wide, twist, deep, color, caliper, tyre, slick, stripe, cover})`: a whole wheel with tread, rim, brake disc and caliper. at: the middle of its width. side: 1 on the z side, -1 on the other. slick: true has no tread, stripe: a material for a ring on its flank. spokes: 5, split: 0.16 makes pairs of them; wide: [0.075, 0.05] at the hub and at the rim; twist: 12 turns them; cover: a material closes the rim.
</skin>

<templates>
Things that were built with these numbers and looked right. Every numbered block is ONE component and ONE call: put it between `return await three(async () => {` and `})`, judge its picture, turn it with `ground_drag`, judge again, put it right, and only then send the next block. Change what the request wants different before you send it. "kits:" says what must be there besides base, light, stage and camera.

<car>
A red mid-engine sports car, 4.53 m long, 1.94 wide, 1.21 high, its front to +x. kits: form, panel.
1. The skin, one smooth sheet:
    clear(); B = 'Car/Body'; L = 'Car/Lining'; red = 'car-paint #c4060c'; black = 'matte #08090a'; gloss = {color: '#050607', roughness: .15, specularIntensity: .35};
    // cm: [x, 9 points [out, up, forward]: underside, sill, flank, widest, wing outside, wing inside, roof rail, roof, middle]
    NET = [
    [-224, [[36,26,12],[38,36,5],[40,50],[40,68,4],[38,85,4],[36,93.5,1],[30,96,2],[17,96.5,8],[0,96.5,16]]],
    [-214, [[76,22,6],[84,34],[88,50],[88,68],[85,85],[76,94],[55,95.5],[28,96],[0,96.5]]],
    [-188, [[86,16],[94,28],[97,46],[98,68],[93,90],[77,98],[54,96],[28,98.5],[0,99]]],
    [-139, [[90,13],[97,22],[98.5,42],[100,68],[95,93],[76,101],[55,100],[30,106.5],[0,108]]],
    [-85, [[88,12],[94,20],[90,38],[95,66],[91,89],[76,98],[56,110],[30,116.5],[0,118]]],
    [-20, [[86,12],[92,19],[83,36],[92,64],[89,82],[79,91],[58,115],[32,122.5],[0,124]]],
    [35, [[86,12],[92,19],[84,36],[92,61],[90,79],[79,87],[60,110],[34,118],[0,119.5]]],
    [85, [[88,12],[94,20],[91,38],[95,61],[91,80],[77,86],[60,90],[36,96],[0,98]]],
    [126, [[90,12],[96,20],[98,40],[98.5,62],[91,82],[73,85],[50,75],[27,77],[0,78.5]]],
    [172, [[86,12],[93,20],[95,36],[93,54],[86,71],[69,74],[48,64],[26,65],[0,66]]],
    [210, [[70,13],[75,19],[76,31],[73,43],[67,52,-2],[55,56,-4],[40,54,-5],[22,54.5,-6],[0,55,-6]]],
    [229, [[32,13,-3],[33,19,-2],[34,29],[33,38],[30,44,-2],[26,46.5,-4.5],[20,48,-6.5],[10,49,-8],[0,49,-9]]]].map(([x, r]) => [x / 100, r.map(p => p.map(v => v / 100))]);
    const tip = ([x, r]) => [x, r.map(([o, ...q], i) => [i ? 0 : .001, ...q])]; NET = [tip(NET[0]), ...NET, tip(NET.at(-1))];
    await put(B, red, shell(NET)); await put(L, {color: '#08090a', roughness: .9, side: 2}, at(shell(NET), [0,0,0],[0,0,0],[.985,.98,.97]));
    AXLES = [[1.26,.345,.235],[-1.39,.355,.29]]; const ring = (x, r, n) => times(n, i => [x + r * Math.cos(i * .1309), .35 + r * Math.sin(i * .1309)]);
    for (const [x, r] of AXLES) { await hole(B, ring(x, r + .03, 48)); await hole(L, ring(x, r + .036, 48)); }
    await put('Car/Core', black, [[[.5,.58,1.15],[.9,.3,1.55],[1.05,.62,-1.4],[2,.05,0]].map(([l, h, x], i) => at(box(l, h, i > 2 ? 1.7 : 1.34, .03), [x, .12, 0])), AXLES.map(([x, r]) => both(bar(ring(x, r + .028, 25).map(p => [...p, .77]), [.01,.29], {up: [0,0,1]})))]);
    await turn('Car');
   Judge: low nose, wings higher than the bonnet, doors drawn in, smooth reflections.
2. The glass, outlines [x, z] seen from above:
    over = {from: '+y'}; tint = {color: '#0b1114', roughness: .03, transparent: true, opacity: .45}; flip = o => o.map(([x, z]) => [x, -z]); mirror = o => [...o, ...flip(o).reverse()];
    const pane = curve([[.62,.74],[.3,.75],[-.2,.75],[-.6,.725],[-.93,.67],[-.6,.61],[-.2,.59],[.15,.585],[.4,.635]], 4), lid = (a, b, w, v, r) => fillet([[a, w], [b, v], [b, -v], [a, -w]], r);
    await panel('Car/Frame', gloss, B, mirror(curve([[1.08,0],[1.03,.35],[.88,.62],[.7,.755],[.3,.77],[-.2,.77],[-.6,.745],[-1.02,.67],[-.6,.585],[-.2,.565],[.12,.56],[.27,.45],[.31,.2],[.32,0]], 4)), {...over, gap: .005, deep: .004});
    await panel('Car/Engine lid', red, B, lid(-.62, -1.82, .5, .56, .1), {...over, gap: .005}); await panel('Car/Engine frame', gloss, 'Car/Engine lid', lid(-.68, -1.54, .41, .36, .07), {...over, gap: .003});
    for (const [n, of, o] of [['Windscreen', 'Frame', mirror(curve([[1.045,0],[.995,.34],[.86,.57],[.74,.67],[.5,.6],[.35,.46],[.355,.2],[.36,0]], 4))], ['Engine glass', 'Engine frame', lid(-.73, -1.49, .36, .31, .05)], ['Window right', 'Frame', pane], ['Window left', 'Frame', flip(pane)]]) {
      await panel('Car/' + n, tint, 'Car/' + of, o, {...over, gap: .002, deep: .004}); await hole(L, o, {...over, deep: 0}); }
    await turn('Car', {pitch: 25});
   Judge: thin black pillars, the side window ends in a point.
3. Cabin and engine:
    const seat = z => [[.32,0,0],[.09,-.2,.05],[.09,.2,.05]].map(([w, q, h]) => at(plate([[.22,.2],[.24, .42 + h], [-.12, .38 + h], [-.38 + h, .8],[-.44, h ? .84 : 1.02],[-.54, h ? .82 : 1],[-.36,.2]], w, {round: .05, edge: .04}), [0, 0, z + q]));
    await put('Car/Seats', 'leather #a8643a', [seat(.36), seat(-.36)], {smooth: 60});
    await put('Car/Dashboard', 'leather #1c1c1e', [plate([[1,.4],[.98,.78],[.72,.8],[.56,.74],[.7,.4]], 1.3, {round: .05, edge: .04}), at(box(.1, .92, 1.1, .03), [-.62,.15,0])]);
    await put('Car/Steering wheel', 'leather #151517', at([pipe(circle(.175).map(([x, z]) => [x, 0, z]), .016, {closed: true}), at(box(.32, .02, .05), [0,-.02,0])], [.42,.76,-.36],[0,90,65]));
    await put('Car/Engine', 'rough-metal #3a3d42', [at(box(.8, .12, .62, .03), [-1.1,.7,0]), both(row(5, [-.12,0,0], pipe([[-.84,.86,.18],[-.84,.9,.08],[-.84,.84,0]], .022, {bend: .04})))]);
    await put('Car/Engine covers', {word: 'rough-metal', color: '#c4121a', metalness: .2}, both([at(box(.62, .13, .17, .05), [-1.09,.8,.19]), row(9, [-.06,0,0], at(box(.012, .01, .13, .003), [-.85,.928,.19]))]));
    await turn('Car', {pitch: 40});
   Judge: two seats, two red covers under the rear glass, nothing pokes through.
4. The wheels:
    let i = 0; for (const [x, r, width] of AXLES) for (const side of [1,-1]) await wheel('Car/Wheel ' + ++i, {at: [x, r, side * (.95 - width / 2)], side, r, width, rim: .268, split: .15, wide: [.05,.036], caliper: '#e3b505'});
    await turn('Car', {pitch: 5});
   Judge: they fill the arches, five double spokes each.
5. The headlights and the bonnet:
    const lamp = fillet([[2.12,.6],[1.92,.595],[1.7,.665],[1.24,.765],[1.34,.805],[1.7,.825],[1.95,.755]], .03), on = (line, step, lift, f) => both(trace(L, line, {...over, step, lift}).map(p => at(f, p, [0,0,-30]))), eyes = [[1.98,.65],[1.74,.725]];
    for (const [n, o] of [['right', lamp], ['left', flip(lamp)]]) { await panel('Car/Headlight ' + n, {...tint, opacity: .2}, B, o, {...over, gap: .004, deep: .004}); await panel('Car/Lamp bowl ' + n, gloss, L, o, {...over, keep: true, lift: .001, deep: 0}); }
    await put('Car/Day lights', 'glow #f4f8ff', on([[1.98,.725],[1.7,.8],[1.36,.792]], .034, .006, ball(.009)));
    await put('Car/Lenses', 'metal #dfe5ec', on(eyes, .13, .004, turned([[.034,0],[.041,.012],[.022,.004],[.018,.014],[0,.018]])));
    await panel('Car/Bonnet', red, B, fillet(mirror([[2.1,.22],[1.9,.5],[1.4,.66],[1.0,.63],[1.12,.25]]), .2), {...over, gap: .004});
    await turn('Car', {yaw: 60, pitch: 15});
   Judge: long lamps up the wings, small lights and three lenses in each.
6. The front intake:
    open = async (o, from) => { await hole(B, fillet(o, .03), {from, deep: .012, dark: true}); await hole(L, o, {from, deep: 0}); };
    mesh = (x, y, w, h) => [at(box(.01, h, w, 0), [x > 0 ? x - .03 : x + .03, y, 0]), row(w * 50, [0,0,.02], at(box(.005, h, .004, 0), [x, y, .01 - w / 2])), row(h * 50, [0,.02,0], at(box(.005, .004, w, 0), [x, y, 0]))];
    await open([[-.66,.18],[.66,.18],[.73,.31],[.62,.38],[.3,.335],[-.3,.335],[-.62,.38],[-.73,.31]], '+x');
    await put('Car/Front mesh', 'matte #2b2e32', mesh(2.03, .15, 1.36, .24));
    await put('Car/Front wings', gloss, both(wing([[2.27,.225,.1,.13,-8],[2.25,.24,.35,.13,-8],[2.16,.27,.6,.12,-8]])));
    await put('Car/Splitter', gloss, at(plate(mirror(curve([[2.29,0],[2.24,.38],[2.07,.7],[1.8,.86],[1.7,0]], 5)), .016), [0,.12,0],[-90,0,0]));
    await turn('Car', {yaw: 75, pitch: 4});
   Judge: one wide low mouth, a black wing each side, a thin splitter.
7. The flanks, doors and mirrors:
    await panel('Car/Doors', red, B, fillet([[-.5,.2],[.68,.2],[.76,.5],[.66,.97],[-.46,.97],[-.6,.6]], .06), {gap: .006});
    await panel('Car/Side intakes', black, B, fillet([[-.68,.5],[-.7,.68],[-.98,.85],[-1.0,.76],[-.84,.55]], .03), {lift: -.012, deep: .014, dark: true});
    await hole('Car/Doors', fillet([[-.24,.74],[-.24,.79],[-.42,.81],[-.42,.76]], .02), {deep: .02}); await put('Car/Handles', red, both(bar(trace(L, [[-.24,.785],[-.42,.805]], {lift: .018}), [.016,.012])));
    await panel('Car/Fuel flap', red, B, circle(.07, 40).map(([x, y]) => [x - 1.2, y + .84]), {from: '-z', gap: .004});
    await put('Car/Mirrors', red, both([at(warp(ball(1), p => p.map((v, i) => Math.sign(v) * Math.abs(v) ** .75 * [v < 0 ? .03 : .11, .06, .11][i]), 0), [.57,.94,.94],[0,-12,0]), bar(curve([[.66,.86,.76],[.64,.89,.82],[.6,.93,.88]]), [.05,.016])]), {smooth: 180}); await put('Car/Mirror glass', 'metal #dfe5ea', both(at(ball(1), [.541,.94,.934],[0,-12,0],[.006,.048,.092])));
    await put('Car/Trim', gloss, [both(bar([[-.98,.125,.885],[.84,.125,.885]], [.07,.03])), bar(trace('Car/Windscreen', curve([[.95,-.42],[1.015,-.15],[1.0,.25]]), {...over, lift: .012}), [.014,.012])]);
    await turn('Car', {yaw: 10, pitch: 5});
   Judge: sunk handles, an intake behind the doors, a fuel flap on the left wing only.
8. The tail:
    await open([[-.54,.7],[.54,.7],[.56,.84],[-.56,.84]], '-x'); await open([[-.7,.2],[.7,.2],[.68,.38],[.3,.45],[-.3,.45],[-.68,.38]], '-x');
    await panel('Car/Rear bumper', red, B, [[-.9,.1],[.9,.1],[.9,.61],[-.9,.61]], {from: '-x', gap: .005}); const far = (x, y, z, p) => at(turned(p, {hollow: true}), [x, y, z], [0,0,90]), lamps = p => both(far(-2.1, .77, .69, p));
    await put('Car/Rear mesh', 'matte #2b2e32', [mesh(-2.12, .66, 1.2, .22), mesh(-2.08, .18, 1.4, .3)]);
    await put('Car/Tail lamp rims', gloss, lamps([[.082,0],[.098,0],[.098,.12],[.082,.125]])); await put('Car/Tail lamps', 'glossy-plastic #a30a10', lamps([[0,0],[.084,0],[.084,.1],[.06,.115],[0,.12]])); await put('Car/Tail lights', 'glow #ff2a1c', lamps([[.05,.1],[.064,.1],[.064,.119],[.05,.121]]));
    await put('Car/Exhausts', 'metal #b9bdc2', row(3, [0,0,.12], far(-2.07, .365, -.12, [[.047,0],[.054,0],[.054,.2],[.047,.2]])));
    await put('Car/Number plate', 'plastic #d9dad6', at(box(.012, .11, .5, .004), [-2.236,.515,0]));
    await put('Car/Diffuser', gloss, [at(box(.45, .02, 1.36, .006), [-1.99,.17,0],[0,0,-14]), row(7, [0,0,.18], at(plate([[-1.8,.11],[-2.18,.16],[-2.22,.27],[-1.8,.2]], .012), [0,0,-.54]))]);
    await turn('Car', {yaw: -65, pitch: 5});
   Judge: one round lamp each side stands proud, three exhausts, upright fins.
9. The four sides:
    check(); await look('Car');
   Judge: both sides alike, all wheels on the ground.
10. The picture:
    await stage({light: 'showroom'}); await shot('Car', {eye: [4.6,.95,3.5], aim: [.12,.5,0], lens: 45}); await look();
   Judge: front and side, clean lines of light, nothing cut off.
</car>

<supercar>
A wedge-shaped super sports car, twelve cylinders behind the seats, 4.78 m long, its front to +x. kits: form, panel.
1. The body, folded like sheet metal (net in cm):
    clear();
    paintC = 'glossy-plastic #e8b400'; red = '#c81e1e'; black = 'matte #060708'; gloss = 'glossy-plastic #08090b'; satin = 'plastic #15161a';
    NET = [
    [-232, [[0.1, 24, 14], [0, 28, 12], [0, 45, 6], [0, 68], [0, 86], [0, 89], [0, 91], [0, 92], [0, 92]], 3],
    [-220, [[82, 24, 10], [90, 28, 8], [95, 46, 4], [96, 70], [88, 87], [70, 90, -4], [50, 91, -8], [25, 92, -11], [0, 92, -12]], 3],
    [-190, [[84, 18], [96, 22], [100, 44], [102, 72], [91, 90], [72, 91], [52, 94], [26, 96], [0, 96]]],
    [-137, [[86, 14], [98, 17], [102, 43], [103, 73], [92, 91], [74, 92], [52, 102], [27, 105], [0, 106]]],
    [-85, [[86, 13], [100, 15], [99, 40], [101, 70], [91, 87], [77, 90], [53, 109], [28, 113], [0, 113]]],
    [-40, [[84, 12], [98, 14], [86, 36], [93, 66], [87, 80], [78, 85], [54, 112], [28, 115], [0, 116]]],
    [10, [[84, 12], [97, 14], [84, 35], [92, 63], [86, 76], [79, 80], [55, 109], [28, 114], [0, 114]]],
    [60, [[84, 12], [95, 14], [87, 37], [94, 62], [88, 75], [77, 78], [60, 93], [30, 98], [0, 99]]],
    [100, [[82, 12], [94, 14], [95, 40], [97, 62], [90, 78], [73, 78], [54, 80], [29, 85], [0, 86]]],
    [133, [[80, 12], [93, 14], [97, 40], [99, 62], [89, 78], [70, 75], [50, 73], [27, 75], [0, 76]]],
    [175, [[80, 12], [93, 13], [95, 35], [95, 53], [86, 67], [66, 65], [46, 61], [24, 61], [0, 61]]],
    [200, [[80, 12], [90, 13], [91, 31], [90, 45], [83, 56], [62, 54, 9], [42, 51, 19], [21, 48, 29], [0, 46, 38]], 3],
    [238, [[0, 12, -6], [0, 13, -5], [0, 31, -2], [0, 40], [0, 45], [0, 45], [0, 45], [0, 45], [0, 46]], 3]].map(([x, p, n]) => [x / 100, p.map(q => q.map(v => v / 100)), n]);
    const fold = {sharp: [1, 2, 3, 4, 5, 6], tight: [7], k: 5};
    await put('Car/Body', paintC, shell(NET, fold)); await put('Car/Lining', black, shell(NET.map(([x, p, n]) => [x * 0.985, p.map(([o, u, f]) => [o * 0.97, u * 0.96 + 0.004, f]), n]), fold));
    await turn('Car');
   Judge: from the side one straight line from the nose to the roof, crisp edges.
2. The wheel arches, the floor with its splitter, darkness inside:
    AX = [[1.33, 0.345], [-1.37, 0.36]]; pair = (o, i = 1) => [...o, ...o.filter(p => p[i]).reverse().map(([a, b]) => i ? [a, -b] : [-a, b])];
    carve = async (o, more) => { for (const b of ['Car/Body', 'Car/Lining']) await hole(b, o, {deep: 0.03, ...more}); };
    for (const [x, r] of AX) for (const s of [1, -1]) await carve(pair([[0.34, 1], [0.68, 0.8], [1.03, 0.2], [1.02, -0.8]], 0).map(([a, c]) => [x + a * (r + 0.04), r + c * (r + 0.04)]), {from: s > 0 ? '+z' : '-z', within: [1.35 * s - 0.65, 1.35 * s + 0.65]});
    const layer = (o, y1, y2) => at(plate(pair(o), y2 - y1), [0, (y1 + y2) / 2, 0], [-90, 0, 0]), block = (w, h, d, ...p) => at(box(w, h, d, 0), p);
    await put('Car/Floor', satin, [layer([[2.42, 0], [2.06, 0.93], [1.8, 0.93], [1.74, 0.6], [0.92, 0.6], [0.88, 0.97], [-0.88, 1.01], [-0.96, 0.58], [-1.9, 0.58]], 0.09, 0.12), both(bar([[0.88, 0.15, 0.95], [-0.9, 0.15, 1.01]], [0.03, 0.07]))]);
    await put('Car/Core', black, [layer([[2.24, 0], [1.9, 0.8], [1.8, 0.8], [1.76, 0.55], [0.85, 0.55], [0.8, 0.74], [-0.82, 0.74], [-0.92, 0.55], [-2.1, 0.55]], 0.12, 0.46), block(1.6, 0.32, 1.44, 0, 0.44, 0), block(0.06, 0.45, 1.76, -2.12, 0.42, 0), both([block(1.3, 0.42, 0.04, -1.45, 0.44, 0.56), block(0.7, 0.2, 0.04, -0.95, 0.8, 0.47), block(0.5, 0.28, 0.04, 1.1, 0.44, 0.56), block(0.03, 0.62, 0.4, -0.955, 0.13, 0.76)])]);
    await turn('Car', {yaw: 50});
   Judge: arches with straight edges, a flat splitter, black inside.
3. The glass and the bonnet:
    await panel('Car/Windscreen', gloss, 'Car/Body', pair([[1.04, 0], [0.96, 0.42], [0.84, 0.6], [0.5, 0.59], [0.1, 0.52], [0.04, 0]]), {from: '+y', gap: 0.006, lift: -0.003});
    await panel('Car/Windows', gloss, 'Car/Body', [[0.82, 0.8], [0.5, 0.94], [0.08, 1.065], [-0.3, 1.09], [-0.6, 0.97], [-0.45, 0.87], [0.1, 0.825]], {gap: 0.006, lift: -0.004});
    await panel('Car/Bonnet', paintC, 'Car/Body', pair([[1.13, 0], [1.1, 0.56], [1.75, 0.43], [2.12, 0.2], [2.2, 0]]), {from: '+y', gap: 0.007});
    await put('Car/Seams', black, both([[[1.73, 0.4], [1.85, 0.47], [1.94, 0.5]], [[-1.78, 0.45], [-2, 0.55], [-2.16, 0.58]], circle(0.065, 6).map(([x, y]) => [x - 1.02, y + 0.81])].map((l, i) => pipe(trace('Car/Body', l, {closed: i > 1}), 0.003, {closed: i > 1, bend: 0, sides: 8}))));
    await put('Car/Wiper', satin, bar(trace('Car/Windscreen', [[0.93, -0.12], [0.79, 0.45]], {from: '+y', lift: 0.01}), [0.018, 0.01]));
    await turn('Car', {yaw: 50, pitch: 25});
   Judge: the windscreen follows the line of the bonnet, thin pillars.
4. The doors, the intakes behind them and the mirrors:
    await panel('Car/Doors', paintC, 'Car/Body', [[0.84, 0.735], [0.8, 0.5], [0.62, 0.22], [-0.24, 0.22], [-0.42, 0.6], [-0.4, 0.785], [0.1, 0.745]], {gap: 0.008});
    const blade = bar(trace('Car/Body', [[-0.6, 0.66], [-0.8, 0.27]], {lift: -0.05}), [0.012, 0.11], {up: [0.7, 0.3, 0.6]}); await carve([[-0.36, 0.25], [-0.52, 0.66], [-0.84, 0.73], [-0.95, 0.6], [-0.92, 0.25]]); await carve([[-0.68, 0.91], [-0.78, 1.03], [-1.25, 0.955], [-1.2, 0.925]]);
    await put('Car/Side blades', paintC, both(blade)); await put('Car/Mirrors', paintC, both(loft([[0.87, 0.7], [0.93, 1], [1.05, 0.8], [1.07, 0.5]].map(([z, k]) => [[0.1, 0], [0.05, 0.035], [-0.07, 0.05], [-0.09, 0.03], [-0.08, -0.035], [0.04, -0.03]].map(([x, y]) => [0.84 - z * 0.25 + x * k, 0.89 + y * k, z])))));
    await put('Car/Mirror arms', satin, both(bar([[0.72, 0.775, 0.76], [0.61, 0.875, 0.93]], [0.06, 0.014])));
    await turn('Car', {yaw: 20});
   Judge: thin gaps round the doors, behind them a black intake with a blade, a small one above.
5. The front, intakes with Y struts and the lamps:
    mesh = o => plate(o, 0.008, {edge: 0, holes: times(1190, i => [(i % 34 + (i / 34 & 1) / 2) * 0.03, (i / 34 | 0) * 0.026]).filter(([x, y]) => o.every(([a, b], k) => { const [c, d] = o[(k + 1) % o.length]; return (d - b) * (x - a) - (c - a) * (y - b) > 0.017 * Math.hypot(c - a, d - b); })).map(([x, y]) => circle(0.0145, 6).map(([a, b]) => [x + b, y + a]))});
    const mouth = [[0.1, 0.16], [0.25, 0.4], [0.78, 0.47], [0.865, 0.39], [0.81, 0.16]], line = (l, from, lift, wh) => both(bar(trace('Car/Body', l, {from, lift}), wh, {up: [0, 1, 0.3]}));
    const struts = [[[0.6, 0.45], [0.55, 0.32], [0.38, 0.155]], [[0.55, 0.32], [0.71, 0.155]]].map(l => line(l, '+x', -0.03, [0.02, 0.05])), glow = [[[2.06, 0.62], [1.94, 0.68], [1.68, 0.78]], [[1.94, 0.68], [1.98, 0.77]]].map(l => line(l, '+y', 0.003, [0.012, 0.006]));
    for (const s of [1, -1]) { await carve(mouth.map(([z, y]) => [z * s, y]), {from: '+x', within: [1.8, 3]}); await panel(s > 0 ? 'Car/Lamp left' : 'Car/Lamp right', gloss, 'Car/Body', [[2.02, 0.79], [2.13, 0.57], [1.95, 0.57], [1.6, 0.74], [1.62, 0.82]].map(([x, z]) => [x, z * s]), {from: '+y', gap: 0.006, lift: -0.004}); }
    await put('Car/Front mesh', satin, both(at(mesh(mouth.map(([z, y]) => [z / 0.921, y])), [2.29, 0, 0], [0, -112.9, 0])));
    await put('Car/Struts', paintC, struts); await put('Car/Lamp lines', 'glow #eaf4ff', glow);
    await turn('Car', {yaw: 60});
   Judge: a pointed nose, a Y in each intake, a glowing Y in each lamp.
6. The engine cover, black slats with the V12 below:
    const slats = times(6, i => { const x = -0.77 - i * 0.21, w = 0.43 - i * 0.013; return bar(trace('Car/Body', [[x - 0.05, -w], [x + 0.03, -0.15], [x + 0.03, 0.15], [x - 0.05, w]], {from: '+y', lift: -0.02}), [0.15, 0.014], {up: [-0.12, 1, 0]}); });
    await carve(pair([[-0.6, 0], [-0.68, 0.36], [-0.84, 0.44], [-1.9, 0.36], [-2, 0]]), {from: '+y'});
    await put('Car/Slats', satin, slats);
    await put('Car/Engine', 'rough-metal #55585d', [at(box(1.1, 0.1, 0.5), [-1.3, 0.6, 0]), both(row(6, [0.17, 0, 0], at(turned([[0.05, 0], [0.05, 0.16], [0.03, 0.18]]), [-1.72, 0.68, 0.2], [25, 0, 0])))]);
    await put('Car/Engine covers', 'glossy-plastic ' + red, both(at(box(1.05, 0.07, 0.13, 0.02), [-1.3, 0.72, 0.1], [20, 0, 0])));
    await turn('Car', {yaw: 210, pitch: 35});
   Judge: six slats follow the line of the roof, the red engine shines through the gaps.
7. The tail, mesh, Y lamps, diffuser and exhaust:
    const grid = [[0, 0.835], [0.82, 0.825], [0.9, 0.7], [0.84, 0.57], [0.55, 0.54], [0, 0.54]], tail = (s, x) => both(at(s, [x, 0, 0], [0, -82.4, 0]));
    for (const o of [grid, [[0, 0.46], [0.62, 0.46], [0.7, 0.5], [0.86, 0.5], [0.88, 0.42], [0.72, 0.34], [0.66, 0.1], [0, 0.1]]]) await carve(pair(o, 0), {from: '-x', within: [-3, -2], deep: 0.02});
    await put('Car/Tail mesh', satin, tail(mesh(grid), -2.285)); await put('Car/Tail lamps', 'glow #ff2a1c', tail([0.4, 0.57, 0.74].map(z => [[0, 0.09], [130, 0.06], [230, 0.06]].map(([a, l]) => at(at(box(l, 0.016, 0.014, 0.003), [l / 2, 0, 0]), [z, 0.7, 0], [0, 0, a]))), -2.3));
    await put('Car/Diffuser', satin, [at(box(0.75, 0.02, 1.3), [-1.95, 0.2, 0], [0, 0, -14]), [-0.64, -0.34, 0, 0.34, 0.64].map(z => at(plate([[-1.7, 0.1], [-2.22, 0.13], [-2.34, 0.2], [-2.3, z ? 0.42 : 0.25], [-1.7, 0.3]], 0.016), [0, 0, z]))]);
    await put('Car/Exhaust', 'steel', at(plate(circle(0.12, 6), 0.2, {edge: 0.008, holes: [circle(0.1, 6)]}), [-2.21, 0.38, 0], [0, 90, 0]));
    await put('Car/Wing', paintC, wing([[-2.05, 1.07, -0.84, 0.28, 9], [-2.05, 1.07, 0.84, 0.28, 9]], {camber: -0.06}));
    await put('Car/Wing struts', satin, both(at(plate([[-2.02, 0.88], [-2.2, 0.88], [-2.26, 1.09], [-2.13, 1.07]], 0.018), [0, 0, 0.5])));
    await turn('Car', {yaw: 220});
   Judge: mesh over the full width, three red Y on each side, a hexagonal exhaust, a wing.
8. The wheels:
    let i = 0; for (const [x, r] of AX) for (const s of [1, -1]) await wheel('Car/Wheel ' + ++i, {at: [x, r, (x > 0 ? 0.835 : 0.825) * s], side: s, r, width: x > 0 ? 0.255 : 0.35, rim: r * 0.78, spokes: 5, split: 0.22, wide: [0.05, 0.03], color: '#34373d', caliper: red});
    await turn('Car');
   Judge: four wheels on the ground, black spokes, red calipers.
9. The whole thing from four sides:
    check(); await look('Car');
   Judge: both sides alike, nothing hangs in the air.
10. The picture for the person:
    await stage({light: 'showroom'}); await shot('Car', {from: [1, 0.13, 0.62], fill: 0.94}); await look();
   Judge: the nose and one side fill the picture, the edges shine.
</supercar>

<f1>
A Formula 1 car of the 2022 rules, 5.5 m long, 2 m wide, its nose to +x. kits: form, panel.
1. The nose and the tub with the cockpit:
    clear();
    red = 'glossy-plastic #b00c12'; carbon = {word: 'carbon', color: '#17181a', clearcoatRoughness: .25}; dark = 'matte #08090a'; white = 'glossy-plastic #f4f4f2'; number = '27';
    TUB = [
    [2.78, [[0,.165],[.05,.168],[.065,.18],[.06,.21],[.03,.223],[0,.227]]],
    [2.7, [[0,.145],[.08,.15],[.105,.185],[.095,.24],[.05,.262],[0,.268]]],
    [2.35, [[0,.16],[.09,.165],[.12,.21],[.12,.32],[.08,.355],[0,.367]]],
    [1.8, [[0,.25],[.14,.26],[.19,.33],[.2,.5],[.15,.555],[0,.575]]],
    [1.2, [[0,.22],[.2,.225],[.27,.32],[.28,.52],[.21,.61],[0,.635]]],
    [.6, [[0,.1],[.28,.1],[.35,.3],[.36,.54],[.3,.655],[0,.68]]],
    [0, [[0,.06],[.3,.06],[.37,.3],[.37,.56],[.3,.69],[0,.71]]],
    [-.5, [[0,.06],[.3,.06],[.34,.3],[.33,.52],[.2,.66],[0,.7]]]]; TUB.unshift([2.78, TUB[0][1].map(([o, u]) => [0, u])]);
    await put('F1/Nose', red, shell(TUB, {tight: [1,3]})); await put('F1/Lining', dark, shell(TUB, {tight: [1,3], inset: .02}));
    rim = fillet([[.84,-.11],[.84,.11],[.5,.21],[0,.25],[-.16,.2],[-.16,-.2],[0,-.25],[.5,-.21]],.07);
    await put('F1/Rim', dark, pipe(trace('F1/Nose', rim, {from: '+y', closed: true}), .011, {closed: true}));
    for (const p of ['F1/Nose', 'F1/Lining']) await hole(p, rim, {from: '+y'});
    await put('F1/Nose seams', dark, both(pipe(trace('F1/Nose', [[1.96,.27],[1.95,.47],[1.1,.55],[.6,.56]]), .0016)));
    const n = await text('F1/Nose number', white, number, {size: .15, depth: .004, turn: 90, at: [1.62,.59,0]}); n.rotation.z = 1.42;
    await turn('F1');
   Judge: one calm line down to a low blunt tip, an open cockpit.
2. The side pods, the engine cover and the airbox:
    low = [[.33,.06],[.1,.06],[0,.06]]; POD = [
    [.43, [[.3,.37],[.7,.38],[.77,.46],[.75,.6],[.67,.62],[.46,.62],[.35,.6],...low]],
    [.38, [[.3,.35],[.7,.35],[.78,.46],[.77,.61],[.68,.64],[.46,.63],[.35,.6],...low]],
    [.1, [[.3,.14],[.64,.16],[.78,.42],[.78,.61],[.69,.64],[.48,.6],[.35,.6],...low]],
    [-.2, [[.4,.05],[.7,.06],[.79,.36],[.78,.6],[.69,.63],[.5,.55],[.34,.57],[.2,.64],[.1,.68],[0,.69]]],
    [-.5, [[.4,.05],[.71,.06],[.78,.34],[.77,.58],[.68,.6],[.49,.5],[.31,.55],[.18,.74],[.09,.86],[0,.89]]],
    [-.95, [[.4,.05],[.64,.06],[.71,.3],[.71,.51],[.62,.54],[.44,.44],[.26,.5],[.13,.69],[.05,.82],[0,.85]]],
    [-1.4, [[.3,.05],[.42,.06],[.49,.24],[.5,.41],[.43,.44],[.31,.39],[.19,.45],[.09,.61],[.03,.73],[0,.76]]],
    [-1.85, [[.2,.08],[.24,.1],[.27,.21],[.28,.34],[.24,.37],[.19,.36],[.13,.42],[.06,.53],[.02,.62],[0,.65]]],
    [-2.2, [[.1,.17],[.13,.18],[.14,.24],[.14,.31],[.12,.34],[.1,.35],[.08,.38],[.04,.44],[.02,.49],[0,.5]]]]; POD.unshift([.3, POD[0][1].map(([o, u]) => [o * .94,.03 + u * .93])]);
    AIR = [[-.2,.03],[-.11,0],[-.17,-.012],[-.6,0],[-1.3,.09]].map(([x, d], i) => { const y = i > 3 ? -.2 : 0; return [x, [[0,.7 + d + y],[.1 - d, .7 + d + y],[.135 - d, .8 + y],[.085 - d, .93 - d + y],[0,.95 - d + y]]]; });
    await put('F1/Cover', red, shell(POD, {tight: [3,4]})); await put('F1/Airbox', red, shell(AIR));
    await put('F1/Ducts', dark, [shell(POD, {tight: [3,4], inset: .018}), at(ball(.1), [-.35,.815,0],[0,0,0],[1.7,1.05,1.15]), at(box(.02,.25,1.24), [.2,.29,0]), at(box(.02,.4,.6), [.3,.1,0])]);
    await panel('F1/Flank', carbon, 'F1/Cover', [[.2,0],[.05,.2],[-.5,.2],[-1.1,.24],[-1.7,.27],[-2.3,.33],[-2.3,0]]);
    for (let i = 0; i < 6; i++) for (const s of [1,-1]) await hole('F1/Cover', [[0,.62],[-.03,.62],[-.13,.42],[-.1,.42]].map(([x, z]) => [x - .3 - i * .1, s * (z - i * .022)]), {from: '+y'});
    await put('F1/Seams', dark, both([[[-.62,.84],[-.68,.6],[-1.5,.52],[-1.95,.5]],[[.12,.57],[.02,.22]],[[-.95,.48],[-1.05,.25]]].map(l => pipe(trace('F1/Cover', l), .0016))));
    await put('F1/Fin', red, plate(curve([[-.8,.8],[-1.3,.85],[-1.85,.79],[-2,.75],[-2.06,.55],[-1.6,.6],[-.8,.8]]), .01));
    for (const k of [1,-1]) await text('F1/Fin number ' + (k + 2), white, number, {size: .12, depth: .004, turn: 90 - 90 * k, at: [-1.8,.665,.006 * k]});
    await turn('F1');
   Judge: a high wide mouth, a hollow with slots on top, a tight tail.
3. The floor and the diffuser:
    await put('F1/Floor', carbon, shell([
    [.98, [[0,.12],[.25,.2],[.4,.25],[.64,.24,-.1],[.74,.17,-.22]]],[.6, [[0,.06],[.28,.13],[.42,.18],[.7,.17],[.8,.1]]],
    [.3, [[0,.05],[.3,.07],[.45,.09],[.7,.09],[.8,.11]]],[-.4, [[0,.05],[.3,.05],[.5,.05],[.73,.06],[.8,.13]]],
    [-1.2, [[0,.05],[.3,.05],[.5,.05],[.72,.06],[.79,.13]]],[-1.45, [[0,.05],[.3,.05],[.44,.05],[.52,.06],[.56,.12]]],
    [-1.8, [[0,.07],[.3,.07],[.45,.08],[.54,.08],[.57,.1]]],[-2.15, [[0,.2],[.3,.2],[.46,.2],[.55,.14],[.57,.07]]],
    [-2.45, [[0,.33],[.3,.33],[.48,.32],[.56,.22],[.58,.07]]]].map(([x, p]) => [x, [...p, ...p.map(([o, u, f]) => [o, u + .014, f]).reverse()]])));
    await put('F1/Fences', carbon, both([0,1,2,3].map(i => at(plate(curve([[.26,.2],[.2,.06],[-.3,.05],[-.3,.12],[.05,.16],[.26,.2]]), .006), [.7 - i * .06,0,.38 + i * .105],[0,8 + i * 6,0]))));
    await put('F1/Strakes', carbon, [at(box(2.6,.02,.3,.005), [-.6,.034,0]), both([.17,.36].map(z => at(plate([[-1.9,.07],[-2.44,.06],[-2.44,.34],[-2.15,.21]],.007), [0,0, z])))]);
    await turn('F1', {yaw: 150});
   Judge: thin, its edge curls up, fences in front, the diffuser rises behind.
4. The wheels and the suspension:
    let i = 0; for (const [x, w] of [[1.8,.305],[-1.8,.405]]) for (const s of [1,-1]) await wheel('F1/Wheel ' + ++i, {at: [x, .36, s * (1 - w / 2)], side: s, r: .36, width: w, rim: .236, slick: true, cover: 'matte #17181a', stripe: 'matte #e0b912'});
    arms = (hub, ...from) => from.map(p => bar([p, hub],[.05,.015], {round: .5}));
    await put('F1/Suspension', carbon, both([arms([1.8,.47,.72],[1.97,.45,.1],[1.5,.53,.12]), arms([1.8,.24,.72],[2,.3,.08],[1.45,.29,.12]), arms([1.79,.27,.72],[1.68,.51,.12]), arms([1.95,.33,.72],[2.06,.36,.08]),
    arms([-1.8,.45,.63],[-1.45,.3,.2],[-2.05,.4,.08]), arms([-1.8,.24,.63],[-1.45,.24,.3],[-2.12,.25,.08])]));
    drum = (x, z) => [at(turned([[.225,0],[.225,.12],[.16,.16],[0,.16]], {edge: .015}), [x, .36, z + .12],[-90,0,0]), at(turned([[.075,0],[.05,.14],[.045,.14],[.07,0]], {hollow: true}), [x + .06,.38, z - .03],[0,0,-90],[1,1,.55])];
    await put('F1/Brake ducts', carbon, both([drum(1.8,.69), drum(-1.8,.59)]));
    await put('F1/Winglets', carbon, both(bar(curve([[2.12,.58,.7],[1.99,.7,.7],[1.8,.748,.71],[1.65,.725,.73]]), [.13,.006])));
    await turn('F1');
   Judge: four slicks on the ground, thin arms reach to each.
5. The front wing:
    flap = i => both(wing([[2.86,.09,0,.16,3],[2.8,.078,.45,.145,5],[2.68,.075,.8,.125,5],[2.64,.095,.91,.12,4],[2.62,.16,.965,.115,4],[2.6,.24,.985,.11,0]].map(([x, y, z, c, a], k) => [x - (.125 - .007 * k) * i, y + (.056 - .005 * k) * i, z || .04 * i, c, a + (10 - 2 * k) * i]), {camber: -.09, thick: .09}));
    await put('F1/Front wing', carbon, [flap(0), flap(1)]); await put('F1/Front flaps', red, [flap(2), flap(3)]);
    await put('F1/End plates', carbon, both(at(plate(curve([[2.62,.08],[2.5,.05],[2.24,.05],[2.19,.32],[2.26,.37],[2.45,.34],[2.6,.2],[2.62,.08]]), .008), [0,0,.984])));
    await turn('F1');
   Judge: four thin blades, their tips roll up into the end plates.
6. The rear wing:
    roll = s => warp(s, ([x, y, z]) => { const s = z - .4, a = Math.min(s / .09, Math.PI / 2), r = y - .78; return s < 0 ? [x, y, z] : [x, .78 + r * Math.cos(a) - Math.max(0, s - .141), .4 + r * Math.sin(a)]; });
    await put('F1/Rear wing', red, [[[-2.19,.85,0,.28,7],[-2.19,.85,.36,.28,7],[-2.17,.87,.47,.4,3],[-2.16,.87,.54,.45,0],[-2.18,.87,.72,.43,0],[-2.26,.87,.9,.24,0],[-2.26,.87,1.06,.2,0]],[[-2.45,.89,0,.17,25],[-2.45,.89,.36,.17,25],[-2.46,.885,.48,.16,10],[-2.46,.875,.54,.13,2]]].map(r => both(roll(wing(r, {camber: -.06, thick: .06})))));
    beam = both(wing([[-2.18,.42,0,.14,14],[-2.18,.42,.1,.14,14],[-2.2,.4,.475,.14,14]], {camber: -.08}));
    await put('F1/Beam wing', carbon, [beam, at(beam, [-.12,.05,0])]);
    await put('F1/Swan necks', carbon, [both(bar(curve([[-2.06,.4,.09],[-2.06,.68,.09],[-2.14,.87,.09],[-2.24,.9,.09],[-2.31,.86,.09]]), [.05,.012], {up: [0,0,1]})), at(box(.2,.035,.035,.012), [-2.38,.9,0],[0,0,-12])]);
    await put('F1/Tail', carbon, [body([[-2,.16,.5,.26,3],[-2.2,.2,.42,.22,3],[-2.4,.26,.37,.13,3],[-2.58,.28,.36,.09,4]]), at(turned([[.05,0],[.055,.2],[.045,.2],[.04,.02]], {hollow: true}), [-2.12,.45,0],[0,0,80])]);
    await put('F1/Rain light', 'glow #ff2418', [at(box(.012,.075,.06,.004), [-2.585,.283,0]), both(at(box(.012,.2,.008,.003), [-2.6,.55,.488]))]);
    await turn('F1', {yaw: 210});
   Judge: the wing rolls down into its sides, two small blades below, a red lamp.
7. The halo, the driver and the mirrors:
    await put('F1/Halo', carbon, [both(bar(curve([[.76,.865,0],[.757,.865,.03],[.72,.866,.1],[.6,.868,.17],[.4,.865,.24],[.08,.81,.29],[-.12,.71,.3],[-.24,.5,.3]]), [.05,.05], {round: .5})), bar(curve([[.74,.86,0],[.84,.79,0],[.98,.62,0]]), [.022,.07], {round: .5})], {smooth: 60});
    helm = s => at(s, [.06,.715,0],[0,0,0],[1.12,1.05,.95]);
    await put('F1/Helmet', white, helm(ball(.125))); await put('F1/Visor', 'glossy-plastic #0b0d12', helm(new THREE.SphereGeometry(.129,48,16,1.5,3.3,1.15,.6)));
    await put('F1/Headrest', dark, [pipe([[.3,.655,.22],[-.09,.67,.2],[-.09,.67,-.2],[.3,.655,-.22]],.05, {bend: .12}), at(ball(.2,.6), [.05,.53,0])], {smooth: 60});
    await put('F1/Steering wheel', carbon, at([box(.03,.09,.17,.01), both(pipe([[0,.1,.07],[0,.1,.12],[0,0,.11]],.014))],[.48,.54,0],[0,0,20]));
    await put('F1/Mirrors', red, both([at(box(.09,.066,.2,.02), [.6,.7,.56]), bar([[.6,.735,.47],[.58,.6,.32]],[.03,.008]), bar([[.6,.72,.6],[.4,.6,.62]],[.03,.008])])); await put('F1/Mirror glass', 'metal', both(at(box(.008,.046,.17), [.555,.71,.56])));
    await put('F1/Camera', 'glossy-plastic #e0b912', at([box(.14,.045,.045,.015), at(box(.05,.014,.26), [0,.02,0])],[-.3,.935,0]));
    await turn('F1');
   Judge: the helmet below the black hoop, one strut in front, two mirrors.
8. The whole car from four sides:
    check(); await look('F1');
   Judge: both sides alike, low and long, nothing in the air.
9. The picture for the person:
    await stage({light: 'showroom'}); await shot('F1', {from: [1,.22,.75], lens: 85, fill: 1.12}); await look();
   Judge: large, nothing cut off, light runs along the pods.
</f1>

<van>
A camper van of the sixties, 4.28 m long, 1.94 high, its front to +x. kits: form, panel.
1. The skin in two colours:
    clear(); ({sin, cos, abs, max, PI} = Math); teal = 'glossy-plastic #1a7a80'; cream = 'glossy-plastic #efe6d0'; chrome = 'metal #dfe3e6'; black = 'matte #0b0c0d'; U = 'Van/Upper'; D = 'Van/Lower'; L = 'Van/Lining';
    // cm: half width, height, nose, tail
    levels = [[82, 33, 201, -202], [85, 48, 206, -206], [86.5, 78, 209, -208], [86, 106, 208, -207], [83, 140, 198, -202], [79, 163, 190, -196], [76, 174, 185, -191], [68, 185, 174, -179], [42, 193, 145, -148], [0, 195, 110, -110]].map(p => p.map(v => v / 100));
    corner = [[1, 0.8], [1, 0.52], [0.99, 0.3], [0.925, 0.14], [0.74, 0.055], [0.42, 0.015], [0.15, 0], [0, 0]], end = (k, s) => corner.map(([w, b]) => [s * 2, levels.map(p => [p[0] * w, p[1], p[k] - s * (b * (0.4 + 0.7 * p[0]) + 2)])]);
    net = [...end(3, -1).reverse(), ...[-0.7, 0, 0.7].map(x => [x, levels.map(p => p.slice(0, 2))]), ...end(2, 1)];
    await put(U, cream, shell(net)); await put(L, 'matte #b9ae98', shell(net, {inset: 0.03, k: 4}));
    vee = z => 1.12 - 0.7 * max(0, 1 - abs(z) / 0.78) ** 1.6, across = (f, w) => times(45, i => w * (i / 22 - 1)).map(z => [z, f(z)]);
    ring = (f, w, lift, size) => { const y = f(1), lay = (line, from, step) => trace(U, line, {from, lift, step}); return both(bar([...lay(across(f, w).slice(22), '+x', 1), ...lay([[w * 2.4, y], [-w * 2.4, y]], '+z', 0.05), ...lay([[w, y], [0, y]], '-x', 0.05)], size)); };
    await put('Van/Strip', chrome, ring(vee, 0.78, 0.014, [0.012, 0.013]));
    await put('Van/Swage', cream, [ring(vee, 0.78, 0, [0.03, 0.036]), ring(z => 1.71, 0.69, 0.008, [0.03, 0.014])]);
    low = [[3, 1.12], [3, 0], [-3, 0], [-3, 1.12]]; await panel(D, teal, U, low, {within: [0.73, 1]}); await panel('Van/Nose', teal, U, [...across(vee, 0.78), ...low], {from: '+x'}); await panel('Van/Tail', teal, U, low, {from: '-x'});
    await turn('Van');
   Judge: a flat rounded face, a deep V on it.
2. Wheel arches and what is below:
    AXLES = [1.22, -1.18]; arc = (x, r) => times(33, i => [x + r * cos(i * PI / 32), 0.34 + r * sin(i * PI / 32)]);
    for (const x of AXLES) for (const part of [D, L]) await hole(part, [...arc(x, 0.375), [x - 0.375, 0.2], [x + 0.375, 0.2]]);
    await put('Van/Arch lips', teal, both(AXLES.map(x => bar(trace(D, arc(x, 0.382), {lift: 0.004}), [0.02, 0.022], {up: [0, 0, 1]}))));
    await put('Van/Underbody', 'matte #26282a', [at(box(3.7, 0.05, 1.5), [0, 0.38, 0]), AXLES.map(x => pipe([[x, 0.33, -0.7], [x, 0.33, 0.7]], 0.04)), both(AXLES.map(x => bar(arc(x, 0.37).map(p => [...p, 0.45]), [0.012, 0.8], {up: [0, 0, 1]})))]);
    await turn('Van');
   Judge: round arches with a lip, dark inside.
3. Front and rear glass:
    rect = (a, b, c, d) => fillet([[a, c], [b, c], [b, d], [a, d]], 0.06);
    glaze = async (seal, ...panes) => { const rims = []; for (const [name, from, o] of panes) { const rim = pipe(trace(U, o, {from: from.padStart(2, '+'), closed: true, step: 0.06}), 0.012, {closed: true, bend: 0}); rims.push(both(rim));
      await panel('Van/' + name, {color: '#16211f', transparent: true, opacity: 0.32, roughness: 0.02}, U, o, {from, lift: -0.006, deep: 0.004}); await hole(L, o, {from}); } await put('Van/' + seal, 'rubber', rims); };
    await put('Van/Wipers', chrome, [0.12, -0.52].map(z => [[0, 1.19, 0.18, 1.3, 0.02], [0, 1.27, 0.36, 1.33, 0.01]].map(([a, y, b, v, lift]) => bar(trace(U, [[z + a, y], [z + b, v]], {from: '+x', lift, step: 0.1}), [0.009, 0.013]))));
    await glaze('Seals', ['Rear window', '-x', rect(-0.43, 0.43, 1.25, 1.58)], ...[1, -1].map(s => ['Windscreen ' + s, '+x', fillet([[0.03 * s, 1.235], [0.7 * s, 1.25], [0.655 * s, 1.61], [0.03 * s, 1.625]], 0.06)]));
    await turn('Van', {yaw: 50});
   Judge: two panes in front, one behind.
4. The side windows:
    await glaze('Side seals', ['Quarter lights', 'z', fillet([[1.28, 1.23], [1.63, 1.23], [1.54, 1.62], [1.28, 1.62]], 0.05)], ...[0.8, 0.17, -0.39, -1].map((x, i) => ['Side windows ' + i, 'z', rect(x, x + 0.43, 1.23, 1.62)]));
    (await put('Van/Gaps', black, part(L).geometry.clone(), {at: part(L).position.toArray()})).renderOrder = 1;
    await put('Van/Bars', chrome, both([-0.18, -0.79].map(x => at(box(0.014, 0.39, 0.012), [x, 1.23, 0.838], [-8, 0, 0]))));
    await turn('Van');
   Judge: five panes a side.
5. Doors and lids:
    for (const [name, from, o, ...parts] of [['Front doors', 'z', fillet([[0.7, 0.42], [0.79, 0.42], ...arc(1.22, 0.43).slice(9, 29).reverse(), [1.66, 0.68], [1.71, 1.1], [1.6, 1.67], [0.7, 1.67]], 0.05), U, D], ['Cargo door 1', '+z', rect(0.104, 0.65, 0.42, 1.67), U, D], ['Cargo door 2', '+z', rect(-0.45, 0.096, 0.42, 1.67), U, D],
      ['Hatch', '-x', rect(-0.56, 0.56, 1.16, 1.67), U], ['Engine lid', '-x', rect(-0.42, 0.42, 0.5, 1.02), 'Van/Tail']]) for (const of of parts) await panel('Van/' + name + (of === D ? ' below' : ''), of === U ? cream : teal, of, o, {from, gap: 0.007, dark: true});
    await turn('Van', {yaw: -30});
   Judge: thin dark lines, cargo doors on the right.
6. The inside:
    chair = (x, w, z) => [at(box(0.5, 0.23, w, 0.06), [x, 0.71, z]), at(box(0.13, 0.55, w, 0.06), [x - 0.27, 0.86, z], [0, 0, 8])];
    await put('Van/Seats', 'leather #cdbd9c 0.3', [chair(1, 0.52, -0.4), chair(1, 0.52, 0.4), chair(-0.85, 1.3, 0)]);
    await put('Van/Dashboard', teal, at(box(0.2, 0.2, 1.5, 0.05), [1.78, 1, 0]));
    await put('Van/Steering wheel', cream, at([pipe(circle(0.2).map(([x, z]) => [x, 0, z]), 0.012, {closed: true}), pipe([[-0.2, 0, 0], [0.2, 0, 0]], 0.01)], [1.5, 1.21, -0.4], [0, 0, 22]));
    cloth = (x, s) => bar(times(25, i => [x + s * (0.21 - i * 0.005), 1.43, 0.76 + 0.012 * sin(i * 1.6)]), [0.004, 0.42]);
    await put('Van/Curtains', 'check #c9563c 0.12', both([-0.79, -0.18, 0.38].map(x => [cloth(x, 1), cloth(x, -1)])));
    await turn('Van', {yaw: 60});
   Judge: seats, a flat wheel, curtains.
7. The wheels:
    let i = 0; for (const x of AXLES) for (const side of [1, -1]) await wheel('Van/Wheel ' + ++i, {at: [x, 0.33, side * 0.755], side, r: 0.33, width: 0.15, rim: 0.2, deep: 0.03, cover: cream});
    hubs = s => both(AXLES.map(x => at(s, [x, 0.33, 0.755], [90, 0, 0])));
    await put('Van/White walls', 'plastic #efece2', hubs(turned([[0.212, 0.07], [0.222, 0.079], [0.28, 0.079], [0.27, 0.07]], {hollow: true})));
    await put('Van/Hub caps', chrome, hubs(turned(curve([[0.12, 0.035], [0.12, 0.05], [0.1, 0.07], [0.04, 0.085], [0, 0.088]]))));
    await turn('Van');
   Judge: white-wall tyres on the ground.
8. The face:
    on = (part, from, a, b, lift = 0) => trace(part, [[a, b]], {from, lift})[0]; const N = 'Van/Nose', spot = on(N, '+x', 0.56, 0.79), lamp = s => both(at(s, spot, [0, -12, -88]));
    for (const s of [1, -1]) await hole(N, circle(0.1).map(([z, y]) => [z + 0.56 * s, y + 0.79]), {from: '+x'});
    await put('Van/Lamp rims', chrome, lamp([turned([[0.095, -0.01], [0.126, -0.01], [0.114, 0.03], [0.097, 0.028]], {hollow: true}), turned(curve([[0.1, 0.02], [0.078, -0.01], [0.04, -0.024], [0, -0.028]]))]));
    rib = (z, w = Math.sqrt(0.0092 - z * z)) => pipe(curve([[-w, 0.021, z], [0, 0.049 - 3 * z * z, z], [w, 0.021, z]]), 0.0035);
    await put('Van/Lenses', {color: '#e8f0f2', transparent: true, opacity: 0.3}, lamp(times(13, i => rib((i - 6) * 0.0145))));
    await put('Van/Indicators', 'glossy-plastic #e07a12', both(at(ball(0.027, 1.3), on(N, '+x', 0.6, 0.98), [0, -16, -90])));
    plan = curve([[1.68, 0.86], [1.74, 0.885], [1.94, 0.86], [2.06, 0.74], [2.1, 0.42], [2.11, 0]], 6), hoop = (d, h) => bar(plan.map(([x, z]) => [x + d, 0.42, z * (1 + d)]), [0.02, h]);
    bumper = both([hoop(0, 0.13), hoop(0.008, 0.05), at(ball(1), [2.11, 0.42, 0.42], [0, 0, 0], [0.03, 0.115, 0.032]), at(box(0.3, 0.05, 0.05), [1.95, 0.4, 0.42])]); await put('Van/Bumpers', chrome, [bumper, at(bumper, [0, 0, 0], [0, 180, 0])]);
    await put('Van/Mirrors', chrome, both([pipe([[1.66, 1.2, 0.83], [1.69, 1.24, 1], [1.69, 1.36, 1]], 0.007, {bend: 0.08}), at(turned(curve([[0.07, 0], [0.06, 0.02], [0.03, 0.034], [0, 0.038]])), [1.67, 1.42, 1], [0, 8, -90])]));
    await turn('Van', {yaw: 65});
   Judge: round lamps, a wrapped bumper.
9. Tail and flanks:
    lid = 'Van/Engine lid', lamp = (s, lift) => both(at(s, on('Van/Tail', '-x', 0.64, 0.8, lift), [0, 14, 91])), vents = (w, d, a) => both(times(9, i => at(at(box(w, 0.17, 0.005), [0, -0.085, d], [0, a, 0]), on(U, '+z', -1.2 - i * 0.045, 1.39), [-8, 0, 0])));
    await put('Van/Slots', black, vents(0.034, 0, 0)); await put('Van/Louvres', cream, vents(0.026, 0.006, -30));
    await put('Van/Tail lamps', 'glossy-plastic #b3120f', lamp(ball(0.052, 0.7), 0.012));
    await put('Van/Plate', cream, at(box(0.01, 0.12, 0.36), on(lid, '-x', 0, 0.66, 0.006)));
    grip = (p, a = 0) => at(pipe([[0, 0, -0.02], [0, 0, 0.03], [-0.12, 0, 0.03]], 0.01), p, [0, a, 0]);
    await put('Van/Handles', chrome, [lamp(turned([[0.05, 0], [0.066, 0], [0.056, 0.024]], {hollow: true}), 0), at(box(0.05, 0.04, 0.14), on(lid, '-x', 0, 0.8, 0.01)), both(grip([0.84, 1.02, 0.862])), grip([0.05, 1.02, 0.862]), grip(on(lid, '-x', 0.06, 0.94), -90), grip(on('Van/Hatch', '-x', 0.06, 1.2), -90)]);
    await put('Van/Hinges', teal, [0.655, -0.455].flatMap(x => [0.5, 0.98].map(y => at(turned([[0.011, 0], [0.011, 0.07]]), [x, y, 0.862]))));
    await turn('Van', {yaw: -60});
   Judge: louvres, red lamps, handles.
10. The rack with a surfboard:
    await put('Van/Rack', 'steel', [both(pipe([[-1.35, 2, 0.62], [0.95, 2, 0.62]], 0.013)), [-1.3, -0.2, 0.9].map(x => pipe([[x, 1.73, -0.785], [x, 1.99, -0.7], [x, 2, 0], [x, 1.99, 0.7], [x, 1.73, 0.785]], 0.012))]);
    await put('Van/Rack slats', 'oak', row(9, [0, 0, 0.145], at(box(2.36, 0.018, 0.07), [-0.2, 2.012, -0.58])));
    board = (l, w, y) => warp(at(plate(circle(1, 64).map(([x, z]) => [l * x, w * z * (1 - 0.2 * x)]), 0.06, {edge: 0.027}), [0, y, 0.28], [-90, 0, 0]), ([x, v, z]) => [x, v + 0.06 * max(0, x - 0.2) ** 2, z], 2);
    await put('Van/Surfboard', 'glossy-plastic #f1ead8', board(1.33, 0.28, 2.06)); await put('Van/Stripe', 'glossy-plastic #d8542c', [board(1.28, 0.06, 2.067), at(plate([[-1.2, 0], [-1, 0], [-1.13, 0.2], [-1.22, 0.2]], 0.012), [0, 2.08, 0.28])]);
    await put('Van/Blanket', 'check #35566b 0.2', pipe([[-1, 2.115, -0.3], [0.7, 2.115, -0.3]], 0.095));
    await put('Van/Straps', 'leather #4a3020', [-0.8, 0.5].map(x => bar([[2, -0.42], [2.17, -0.4], [2.215, -0.26], [2.1, 0.07], [2.1, 0.49], [2, 0.58]].map(p => [x, ...p]), [0.03, 0.005])));
    await turn('Van', {pitch: 25});
   Judge: its feet stand in the gutter.
11. The four sides:
    check(); await look('Van');
   Judge: both sides alike, wheels on the ground.
12. The picture:
    await stage({light: 'day', sea: 'openSea', y: -0.5, sun: [55, 30], photo: 'quarry_01'}); await put('Beach', 'sand', at(box(80, 1, 24), [0, -1, 6]));
    await shot('Van', {eye: [5.1, 0.95, 4.1], aim: [0.12, 1.02, 0], lens: 50}); await look();
   Judge: large, face and side in the sun.
</van>

<plane>
A two-seat biplane, 7.4 m long, span 9.2 above, 8.6 below, 2.8 high, its nose to +x. kits: form, panel, for the trees and the grass of its last picture nature, wild and tree too.
1. The hull:
    clear(); ({sin, cos, abs, sign, sqrt, min, max, PI} = Math); H = 'Plane/Hull'; over = {from: '+y'}; even = {smooth: 60}; P = (n, ...r) => put('Plane/' + n, ...r);
    red = {color: '#a80d14', roughness: 0.38, clearcoat: 1, clearcoatRoughness: 0.12}; cream = '#efe3c4'; steel = 'steel';
    // [x, underside, upper side, width, how much the stringers show]
    HULL = curve([[0.8, 1.12, 1.88, 0.76, 0], [0.77, 1.05, 1.95, 0.9, 0], [0.4, 1, 1.99, 0.98, 0], [-0.9, 0.97, 2.02, 0.92, 1], [-2.1, 1.06, 2.07, 0.8, 1.5], [-3.4, 1.26, 1.97, 0.56, 1.5], [-4.6, 1.47, 1.88, 0.26, 1.5], [-5.17, 1.57, 1.84, 0.07, 1]]);
    oval = (k, list) => loft(list.map(([x, lo, hi, w, f]) => times(96, i => { const a = i * PI / 48, q = k * (1 + f * (0.98 / cos(a % (PI / 8) - PI / 16) - 1)) / 2, p = v => sign(v) * abs(v) ** 0.86; return [x, (lo + hi) / 2 + q * (hi - lo) * p(sin(a)), q * w * p(cos(a))]; })));
    await P('Hull', red, oval(1, HULL), even);
    await turn('Plane');
   Judge: slim tail, soft lines along the cloth.
2. The wings, cloth over ribs:
    tape = map(await draw(1024, 1024, 'void main() { float d = abs(fract(p.y * 4. + .5) - .5) * .3; gl_FragColor = vec4(vec3(.9 + .1 * F(p, 5.)) * (1. - .25 * S(.0025, .0, abs(d - .022)) - .3 * S(.003, .001, d) * step(.5, fract(p.x * 30.))), 1.); }'), 1 / 1.2, true);
    cloth = {color: cream, map: tape, bumpMap: tape, roughness: 0.42}; redCloth = {...cloth, color: red.color};
    // half span, how square the tip, x of the tip, from it to the front, to the rear, x of the hinge, height, rise, notch
    UP = [4.6, 9, -0.2, 0.78, 0.58, -0.48, 2.68, 0.012, 0.22]; LOW = [4.3, 9, -0.75, 0.76, 0.52, -0.97, 1.04, 0.045];
    // flap 1: before the hinge, -1: behind it
    fabric = (z0, z1, [half, n, x, f, b, hinge, y, rise, notch = 0, thick = 0.12, camber = 0.14], flap) => loft([...times(40, i => i / 40), 0.985, 0.995, 0.999, 1].map(j => { const z = z0 + (z1 - z0) * j, e = sqrt(1 - abs(z / half) ** n), F = x + f * e, R = x - b * e + notch * max(0, 1 - z * z * 3) ** 2, c = F - R, A = flap < 0 ? min(F, hinge - 0.01) : F, B = flap > 0 ? max(R, hinge + 0.01) : R, rib = 1 - 0.09 * abs(sin(PI * z / 0.3)) ** 0.6;
      return times(40, i => { const X = A - (A - B) * (1 + cos(PI * i / 19.5)) / 2, t = max(0, F - X) / (c || 1); return [X, y + rise * z + c * (1 - t) * (camber * t + sign(19.5 - i) * 1.3 * thick * rib * sqrt(t)), z]; }); }));
    for (const [n, w] of [['Upper', UP], ['Lower', LOW]]) { await P(n + ' wing', cloth, both([fabric(0, 2.2, w), fabric(2.2, 3.9, w, 1)]), even);
      await P(n + ' ailerons', cloth, both(fabric(2.21, 3.89, w, -1)), even); await P(n + ' tips', redCloth, both(fabric(3.9, w[0], w)), even); }
    await turn('Plane');
   Judge: upper wing further forward, soft ribs.
3. The tail:
    TAIL = [1.6, 4, -4.98, 0.62, 0.5, -4.98, 1.76, 0, 0, 0.075, 0]; FIN = [1.12, 2.6, -5.2, 0.85, 0.66, -5.2, 0, 0, 0, 0.075, 0];
    await P('Tailplane', cloth, both([fabric(0, 1.6, TAIL, 1), fabric(0.1, 1.6, TAIL, -1)]), even);
    await P('Fin', redCloth, at([fabric(0.1, 1.12, FIN, 1), fabric(-0.2, 1.12, FIN, -1)], [0, 1.62, 0], [-90, 0, 0]), even);
    for (const k of [1, -1]) await text('Plane/Number ' + k, 'matte ' + cream, '27', {size: 0.36, depth: 0.012, at: [-5.51, 1.95, k * 0.024], turn: 90 - k * 93});
    await turn('Plane');
   Judge: gaps before rudder and elevators.
4. Struts and wires:
    ENDS = []; twin = l => l.flatMap(p => [p, [p[0], p[1], -p[2]]]); wire = (a, b, r = 0.0045) => pipe([a, b], r, {sides: 8});
    strut = (a, b, wide) => { ENDS.push(a, b); return loft([a, b].map(([x, y, z]) => times(20, i => [x + wide * cos(i * PI / 10) / 2, y, z + wide * 0.17 * sin(i * PI / 10)]))); };
    u = (x, z) => [x, UP[6] - 0.05 + z * UP[7], z]; l = (x, z) => [x, LOW[6] + 0.08 + z * LOW[7], z]; N = 2.95;
    await P('Struts', red, both([strut(l(-0.25, N), u(0.3, N), 0.1), strut(l(-0.95, N), u(-0.42, N), 0.1), strut(l(-0.9, N), u(0.26, N), 0.08), strut([0.45, 1.93, 0.3], u(0.35, 0.55), 0.08), strut([-0.25, 1.95, 0.28], u(-0.4, 0.55), 0.08), strut([-0.2, 1.95, 0.28], u(0.32, 0.55), 0.06)]), even);
    await P('Wires', steel, both([wire([0.15, 1.9, 1.75], [-0.8, 1.9, 1.75], 0.011), [0.3, 0.335, -0.42, -0.385].map(x => [wire([x - 0.54, 1.1, 0.42], u(x, 2.89)), wire(u(x, 0.58), l(x - 0.54, 2.89))])]));
    await many('Plane/Fittings', steel, box(0.13, 0.024, 0.045), twin(ENDS));
    await turn('Plane', {yaw: 60});
   Judge: struts end in both wings.
5. Engine and propeller:
    X = s => at(s, [0.8, 1.5, 0], [0, 0, -90]); nine = s => X(around(9, s, -90)); out = p => at(turned(p, {edge: 0.002, sides: 32}), [0, 0.2, 0], [90, 0, 0]);
    await P('Cylinders', 'rough-metal #34363a', nine(out(times(30, i => [i % 2 ? 0.084 : 0.07, 0.17 + i * 0.0082]))));
    await P('Heads', 'rough-metal #8d9196', nine([out([...times(15, i => [i % 2 ? 0.102 : 0.086, 0.415 + i * 0.0095]), [0.06, 0.565]]), [-1, 1].map(s => at(box(0.045, 0.16, 0.06, 0.018), [s * 0.055, 0.13, 0.565], [0, s * 14, 0]))]));
    await P('Crankcase', 'rough-metal #6f777d', X([turned([[0.24, 0], [0.24, 0.3], [0.2, 0.34], [0.16, 0.36], [0.1, 0.44], [0.075, 0.55]]), at(bolts(18, 0.185, 0.014), [0, 0.345, 0])]));
    await P('Push rods', steel, nine([-1, 1].map(s => wire([s * 0.03, 0.31, 0.2], [s * 0.055, 0.28, 0.56], 0.008))));
    await P('Exhaust', 'rough-metal #7a6250', [X(pipe(circle(0.45).map(([x, z]) => [x, 0.06, z]), 0.042, {closed: true})), pipe([[0.86, 1.08, 0.15], [0.7, 0.9, 0.23], [0.1, 0.85, 0.27]], 0.045)]);
    layers = map(await draw(512, 512, 'void main() { gl_FragColor = vec4(vec3(.5, .25, .11) * (.4 + .35 * mod(floor(p.y * 8.), 2.) + .7 * F(p, vec2(3., 90.))), 1.); }'), 1 / 0.18, true);
    blades = (r0, k) => X(at(around(2, loft(times(26, i => { const r = r0 + (1.25 - r0) * i / 25, q = r / 1.25, w = k * (0.06 + 0.04 * sin(PI * q)) * sqrt(1.0001 - q ** 14), t = k * (0.062 * max(0, 1 - q * 3.2) ** 2 + 0.022 - 0.016 * q), a = Math.atan(0.24 / max(r, 0.18)); return times(24, j => { const u = w * cos(j * PI / 12), v = t * sin(j * PI / 12); return [u * cos(a) - v * sin(a), u * sin(a) + v * cos(a), r]; }); }))), [0, 0.58, 0], [0, 62, 0]));
    await P('Propeller', {word: 'walnut', map: layers}, blades(0, 1), even);
    await P('Brass', 'gold #c79a4a', [blades(1.08, 1.04), X([at(turned([[0.085, 0], [0.085, 0.014], [0.025, 0.018], [0.025, 0.06]]), [0, 0.64, 0]), at(bolts(8, 0.06, 0.018), [0, 0.654, 0])])]);
    await turn('Plane', {yaw: 60});
   Judge: nine finned cylinders, twisted blades.
6. The undercarriage:
    ring = (r, w, x, y, z) => pipe(circle(r, 80).map(([a, b]) => [x + a, y + b, z]), w, {closed: true}); hub = p => both(at(turned(p), M, [90, 0, 0])); M = [0, 0.36, 0.88];
    await P('Tyres', 'rubber', [both(ring(0.28, 0.08, ...M)), ring(0.048, 0.052, -5, 1.067, 0)]);
    await P('Discs', red, hub([[0.24, -0.05], [0.24, 0.045], [0.2, 0.05], [0.05, 0.085]]));
    await P('Legs', red, both([strut([0.42, 1.08, 0.3], [0.03, 0.38, 0.79], 0.09), strut([-0.42, 1.03, 0.3], [-0.03, 0.38, 0.79], 0.08), wire([0, 0.85, 0.54], [0, 1.05, 0.42], 0.034), strut([-4.75, 1.54, 0], [-4.88, 1.24, 0], 0.05)]), even);
    await P('Axle', steel, [hub([[0.04, 0.07], [0.04, 0.1], [0.02, 0.11]]), both([wire([0, 0.36, 0], [0, 0.36, 0.97], 0.022), wire([0, 0.4, 0.8], [0, 0.88, 0.52], 0.022)]), pipe([[-4.5, 1.5, 0], [-4.95, 1.2, 0], [-5, 1.2, 0.07], [-5, 1.05, 0.07]], 0.014)]);
    await turn('Plane');
   Judge: V legs into the belly.
7. The cockpits:
    two = f => [-0.72, -1.72].map(f); rim = c => circle(1, 64).map(([x, z]) => [c + 0.35 * x, 0.25 * z]);
    await P('Padding', 'leather #5a3218', two(c => [pipe(trace(H, rim(c), {...over, closed: true}), 0.028, {closed: true}), at(box(0.08, 0.5, 0.42, 0.03), [c - 0.17, 1.46, 0], [0, 0, 10]), at(box(0.42, 0.1, 0.42, 0.03), [c, 1.46, 0])]), even);
    await P('Lining', {color: '#5d6250', side: 2}, oval(0.93, HULL.slice(19, 35))); for (const o of [H, 'Plane/Lining']) for (const r of two(rim)) await hole(o, r, {...over, deep: 0.02});
    await P('Belts', 'linen #b9a27a', two(c => both(bar([[c - 0.21, 1.97, 0.1], [c - 0.12, 1.56, 0.09]], [0.045, 0.008], {up: [1, 0.3, 0]}))));
    await P('Dashboards', 'matte #1c1d1f', two(c => [at(box(0.02, 0.25, 0.48), [c + 0.33, 1.68, 0]), wire([c + 0.18, 1.1, 0], [c + 0.12, 1.72, 0], 0.013)]));
    await P('Dials', 'glossy-plastic #e9e4d2', two(c => row(4, [0, 0, 0.11], at(turned([[0.042, 0], [0.042, 0.01]]), [c + 0.32, 1.84, -0.165], [0, 0, 90]))));
    const foot = two(c => trace(H, times(17, i => i * 0.17 - 1.36).map(a => [c + 0.2 + 0.24 * cos(a), 0.29 * sin(a)]), {...over, step: 1})), lift = (l, h) => l.map(([x, y, z]) => [x - h / 2, y + h, z]);
    await P('Windscreens', {color: '#dce8e6', transparent: true, opacity: 0.22, roughness: 0.02}, foot.map(l => bar(lift(l, 0.11), [0.004, 0.24], {up: [-0.5, 1, 0]}))); await P('Frames', steel, foot.map(l => [pipe(lift(l, 0.215), 0.007), [0, 5, 11, 16].map(i => wire(l[i], lift(l, 0.215)[i], 0.006))]));
    await turn('Plane', {pitch: 35});
   Judge: leather rims, seats, dials.
8. Panels and small parts:
    flank = [[0.68, 1.1], [0.68, 1.92], [-0.12, 1.94], [-0.12, 1.08]]; F = 'Plane/Side panels';
    await many('Plane/Fasteners', steel, ball(0.007), twin(trace(H, grow(flank, -0.025), {closed: true, step: 0.075}))); await panel(F, red, H, flank, {gap: 0.008, dark: true});
    for (const o of [H, F]) await panel(o + ' flash', 'glossy-plastic ' + cream, o, [[0.7, 1.68], [-1.95, 1.8], [-1.75, 1.67], [-4.7, 1.74], [-2.15, 1.54], [-2.35, 1.66], [0.7, 1.5]], {keep: true, lift: 0.002, deep: 0});
    await P('Louvres', red, both(row(7, [-0.06, 0, 0], at(ball(1), [0.5, 1.33, 0.482], [0, 0, -8], [0.014, 0.08, 0.02]))));
    await P('Tubes and hinges', steel, [wire([0.03, 1.88, 2.95], [0.45, 1.88, 2.95], 0.009), at(turned([[0.05, 0], [0.05, 0.03]]), [0.1, 2.77, 0.25]), both([wire([-4.95, 2.45, 0], [-4.7, 1.78, 1.15]), wire([-4.75, 1.5, 0.03], [-4.7, 1.74, 1.15]), [2.5, 3.05, 3.6].map(z => [UP, LOW].map(w => at(box(0.1, 0.014, 0.025), [w[5], w[6] + w[7] * z + 0.065, z])))])]);
    await many('Plane/Lamps', 'glossy-plastic #fff', ball(0.03), [[-0.2, 2.735, 4.6, 0, 1, '#1f9d55'], [-0.2, 2.735, -4.6, 0, 1, '#e02218']]);
    await turn('Plane');
   Judge: fasteners, louvres, a flash to the tail.
9. On its wheels, four sides:
    part('Plane').rotation.z = 0.192; check(); await look('Plane');
   Judge: both sides alike, the tail wheel on the ground.
10. The picture:
    await stage({ground: 'grass #858f4e', sun: [38, 24], photo: 'spruit_sunrise'}); for (let i = 0; i < 11; i++) await tree('Field/Tree ' + i, 'oak', {height: 9 + 6 * rnd(i), at: [i * 9 - 62, 0, -66 - i % 3 * 6], color: '#56692f'});
    await grass({at: [1, 0, 4], n: 16000, height: 0.1, color: '#858f4e'}); await shot('Plane', {eye: [5.6, 1.7, 8], aim: [-0.6, 1.45, 0], lens: 43}); await look();
   Judge: like a photo.
</plane>
</templates>
</3d_Threejs_vehicles>