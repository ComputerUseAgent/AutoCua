<3d_Threejs>
What this skill is for: to draw anything so that it looks real, in 3D: a mountain, an animal, a person, a tree, a flower, fruit, a rock, a pond, a house, a car, furniture, a cup. You draw it by hand, with the mouse, the keyboard and your eyes. It is tuned for one website, the three.js editor: https://threejs.org/editor/ (free, no account). A drawing sheet comes with this skill. You put it on that page, and from then on one drag is one part: a wall, a leg, a cushion.
Draw what the request names and nothing else. "A house" is a house: no garden, no trees, no car. What belongs to the thing itself is part of it: a house has a door and windows, a chair has a back.
A 3D thing is made here, never by a script of your own, a coder_agent or a browser_agent.

<start>
1. Open the address in the browser the user names, else the way <browser_guidelines> says. The editor is open when you see "File  Edit  Add  View" at the top left of the page.
2. "File" has no [id]: ground_click on the word. Look. Then ground_click on "Import" in the list that opened.
3. The file window of the system is open now. Give it the sheet, all in one turn:
    - Mac: typewrite {"value": "/"}, wait {"value": "1"}, typewrite {"value": "{skill_folder}3d_Threejs_sheet.json"}, wait {"value": "1"}, hotkey {"value": "enter"}, wait {"value": "1"}, hotkey {"value": "enter"}. The "/" opens the field for the path. Only when no field came: hotkey {"value": "cmd+shift+g"}, then the path
    - Windows: typewrite {"value": "{skill_folder}3d_Threejs_sheet.json"}, wait {"value": "1"}, hotkey {"value": "enter"}
    - Linux: hotkey {"value": "ctrl+l"}, wait {"value": "1"}, typewrite {"value": "{skill_folder}3d_Threejs_sheet.json"}, wait {"value": "1"}, hotkey {"value": "enter"}
4. The file window is gone and the list on the right begins with "SHEET IS IN, NOW PROJECT > PLAY": it worked. The menu may still look open, because the mouse stands on it: never mind, do not import again. ground_click on the tab "PROJECT" at the top right (it has no [id]). Look. Then left_click the button "PLAY" in that tab. It is not the small triangle at the bottom.
5. One second later the sheet covers the page. "WORKING" in the line "Answer", now or later: wait {"value": "2"}, then look again. The line "Answer" says "The sheet is open. It is empty.", or which parts of an older drawing it holds. When it asks for "Fit the ruler", do that first. "Draw a sofa" with older parts there: left_click "New" first, also when the older thing is a sofa too, the user wants a new one. Keep them only for a request about what is there ("make the roof red"). When "Answer" says that somebody made them without this sheet, ask the user before "New".
6. No sheet after 3 seconds: look at the tab PROJECT again. "STOP" stands where "PLAY" was: click it, then "PLAY" once more. Nothing at all: do 2 to 4 again.
</start>

<sheet>
1. On the left you draw, on squared paper, one view at a time: VIEW Front, Right, Back, Left or Top. On the right is the same thing live in 3D, above from the front, below from the back.
2. Every place is three numbers in metres: x to the right, y up, z towards you. The ground is y 0. Stand the thing on it, its middle at x 0 and z 0, its front towards you. On the sheet "20 cm" all numbers are centimetres.
3. Choose the SHEET first, the smallest one that holds the whole thing: 20 cm for a cup, 2 m for a chair, 6 m for a sofa, a car or a bed, 14 m for a house, 40 m for a large building and for a mountain.
4. The bold numbers at the edge are metres, the thin ones below them are the points for your ground tools. The line "Ruler" tells how to make such a point from metres, for every view. What comes out goes into ground_click and ground_drag as it is, it is no pixel and nothing has to be converted. An example, for the 2 m sheet:
    Front 340+300x, Right 340-300z, Back 340-300x, Left 340+300z, down 860-461.3y; Top 340+300x, down 430+461.3z
    In the Front view x -0.2, y 0.5 is: across 340 + 300 * -0.2 = 280, down 860 - 461.3 * 0.5 = 629. So the point is 280, 629. In the Right view z -0.2, y 0.5 is 340 - 300 * -0.2 = 400, 629.
    Your own sheet has other numbers. Read them once after you chose the SHEET, they stay until you choose another one.
5. Below the sheet are the buttons and four lines, all with an [id]: "Part", "Code", "Ruler", "Answer". "Answer" tells what your last turn did, faults first. Read it before you look at the picture.
</sheet>

<draw_a_part>
Three calls make one part, always in this order:
    1. input {"id": <Part>, "value": "Chair/Leg; walnut; z 0.18 0.22"}
    2. left_click {"id": <the pen, here Block>, "clicks": 1}. The pen stays until you take another one.
    3. ground_drag from one corner to the opposite corner. A pen that asks for a line gets one ground_click for each point, and "clicks": 2 on the last one.
The drag gives two sizes, the Part line gives the third one, the depth: z in Front and Back, x in Right and Left, y in Top.
The Part line, with ; between: name; material; depth; more.
    - Name: "Chair/Leg": the thing, a slash, the part. A second Leg gets its number by itself.
    - Material, one word, and a colour when you want another: oak, walnut, wood, leather, linen, cotton, knit, velvet, brick, stone, marble, concrete, plaster, tiles, metal, steel, gold, brass, copper, glass, ceramic, plastic, glossy, rubber, matte, car-paint, glow. "linen #3f5f6e", "glossy red".
      Grown things have their own relief, spots and shine: apple, pear, tomato, lemon, orangepeel, pumpkin, banana, strawberry, potato, mushroom, nut, bread, cheese, chocolate, skin, hair of an animal (see <clay>), bone, shell, leaf, petal, bark, moss, rock, mud, ice, wax, clay. A word like "apple" looks real, "red" never does.
    - Depth: from where to where: z -0.2 0.2
    - round 0.02: rounded edges. taper 0.6: the top is 0.6 times as wide as the foot (1.3: wider). lean 15: its top leans back by 15 degrees, away from you in this view (a pillow, a screen, a book). hollow 0.3: hollow, with walls this thick. thick 0.04: how thick a Rod, Beam or Tube is. 6 times: how many, for Line up and Ring.
Pens, the button "Shapes":
    - Block: a box. Cylinder, Cone: upright, drag the side view. Ball. Each from corner to corner.
    - Disc: round and facing you: a wheel, a clock, a knob. With hollow: a ring.
    - Turned: everything round with an outline of its own: a vase, a cup, a bottle, a lamp, a table leg. In the Front view click the middle of its foot, then its right edge from the bottom to the top.
    - Outline: a flat piece of any shape: a chair back, a side panel, a star. Click its corners one after the other.
    - Body: round on all sides: a car body, a boat, a fish. Click its outline, the depth is how wide it is.
    - Rod (round) and Beam (square): drag from one end to the other, in any direction.
    - Tube: a round bar with bends: a handle, a pipe, a frame. Click along its middle.
    - Cushion: flat and soft with a seam: a seat, a mattress. Pillow: a throw pillow, thick in the middle, thin at its four corners. Both from corner to corner.
    - Wheel: of a car, with tyre and spokes: drag from its middle to its edge. Letters: a word, in quotes in the Part line: Sign "OPEN", its size is the drag.
    - "Smooth is off": click it once, then Turned, Outline and Tube run in a soft curve through your points.
"House pens", "Nature pens" and "Vehicle pens" bring other pens into the same row. Look once after that click: the buttons have new [id]s.
</draw_a_part>

<change_a_part>
The part drawn last is chosen, it has the orange frame. Another one: "Pick", then ground_click on it. Its line comes back into "Part".
    - Apply: the chosen part takes over what the line "Part" says now, a new material, depth, round, taper. The quickest way to refine: no new drag.
    - Size: drag the rectangle it shall fill. Move: drag as far as it shall go. Turn: drag from the point it turns about to where its top shall point.
    - Copy: click where the middle of the copy shall be. Line up, Ring: write "6 times" into Part; Line up: drag from the part to the place of the last one; Ring: click the middle of the ring.
    - Mirror left-right, Mirror front-back: a second one on the other side of x 0 or z 0. One leg and these two buttons are four legs.
    - Cut square, Cut round: drag, and that opening goes through the chosen part.
    - Delete, Undo (takes back your last act, press it again for the one before).
</change_a_part>

<nature>
What has grown, what water, wind and ice have worn, and what is soft has no flat side, no straight edge and no two equal halves. Made of Block, Ball, Cone or Body it is a toy, and everybody sees that at once. So ask first: who made this thing? Then take the pen that works the same way. All but the last are in "Nature pens":
    - It grows leaves: Tree (linden, maple, oak, birch, fir, palm, bush), Plant (rose, tulip, daisy, lily, poppy, sunflower, lavender, fern, hosta, reed, bush): drag from the foot to the top. Grass (lawn, mown, wild, dry, meadow with flowers): in the Top view from corner to corner, or click its outline; y 0 0.1 is how high it grows. The word stands as material in the Part line, a colour behind it is for the flowers: "Rose; rose #f0c020".
    - It broke off a mountain: Rock. Drag from corner to corner for a boulder, or click an uneven outline of 6 to 12 points, from y 0 up and down again, for a cliff, a standing stone, a sea stack, an iceberg. A natural arch is one outline: up, over, and back along its inside, no cut. Material: rock, sandstone, slate, limestone, chalk, basalt (a large one stands in columns), ice, pebble, with a colour word ("red sandstone") or moss ("rock moss"). Always give the depth. Stones: in the Top view the area where they lie, "size 0.1 0.6" from the smallest to the largest; with path, beach, gravel or scree they cover the ground.
    - Water: in the Top view click its shore, or drag: "Pond; pond calm; y 0.02"; also lake, pool (straight sides), river or stream (a band), tropical, breezy, storm. "Sea; sea breezy; y 0.5" goes to the horizon: draw the rock in it first.
    - Water and ice carved it, a mountain or a dune: Mountain, see <land>. Cloud, Fire, Smoke: from corner to corner.
    - It is an animal: Animal. It knows the bones, the muscles, the face, the hooves and the hair: one drag is the whole animal, see <animal>.
    - It is a person: Person. One drag straight up, from the ground between the feet to the top of the head, 1.75 m, sheet 6 m: "Man; man walking, white shirt, grey trousers, grey hair; z 0" or "Woman; woman, green jumper, black hair; z 0" (1.66 m). The colour stands before the piece of clothing (shirt, t-shirt, jumper, trousers). The person looks at you: in the view Right it looks to the right. standing, walking, sitting.
    - It is a fruit or a vegetable: Fruit. It knows the form, the skin, the stalk and the flesh: one drag from its foot to its top is the whole apple, "Apple; apple; z 0", sheet 20 cm (a pumpkin, a melon or a bowl full: 2 m). What lies, a banana, goes from side to side. In the Top view one click lets it down there in its real size: it rolls to rest on the table, in the bowl, between the fruit that is there. So for a bowl of fruit or a still life: first the bowl, then Top, one click for each fruit, the large ones first, the grapes last. Material: apple, banana, orange, lemon, pear, strawberry, tomato, cherry, grapes, watermelon, pumpkin, carrot, pepper, chili, aubergine, peach, plum, pineapple, mushroom, potato, onion, avocado, cucumber, corn, melon. "apple green" is its colour, "apple half" and "melon slice" are cut open, "apple leaf" has a leaf.
    - Another body with a skin, a hand, bread, a shell: "Clay pens", see <clay>.
More than one of them: water first, then large rocks, then Stones and plants, Grass last: it leaves out what stands there already.
"Daylight" puts the thing outdoors: sun, sky and open ground to the horizon in place of the grey studio. What lives, lies or stands outdoors looks real only there: an animal, a tree, a rock, a house. Press it once when the thing stands. It is light, no addition. The ground is a meadow; dry, sand, snow or soil in the Part line before the press gives the ground where the thing lives: "dry" for an elephant. Food, a cup, furniture, a cut flower and a hand stay in the studio.
</nature>

<animal>
Never build an animal from Ball, Body, Limb or clicked outlines when the pen Animal knows it: dog (golden retriever; also black, white, brown, spotted), shepherd dog, wolf, fox, cat (also black, white, ginger, grey), rabbit, squirrel (also grey), horse (also white, black, grey, chestnut, palomino, unicorn), donkey, zebra, cow, pig, wild boar, sheep, lamb, goat (also brown), stag, doe, fawn, bear (also black), polar bear, panda, monkey, lion, tiger (also white), elephant, rhino, giraffe, camel, duck (also white or brown, swimming), swan (also swimming), rooster, hen (also white), parrot (also blue, green), owl (also white, barn), penguin, eagle (also flying), dolphin, shark, whale, sea turtle, fish (goldfish, koi, trout, clownfish).
1. Its real height decides the sheet: 20 cm for a mouse, 2 m for a dog or an eagle, 6 m for a horse or an elephant, 14 m for a giraffe. View Front.
2. Part: "Horse; horse black walking; z 0": the material says which animal, its colour (a word, or #hex for its coat) and what it does: standing, walking, grazing, sitting, lying, flying, where the animal can do that.
3. Animal, then one ground_drag from the ground under its tail to the top over its nose: (-1.3, 0) to (1.3, 2.3) is a horse that looks to the right, from right to left it looks to the left. A drag straight up, as high as it is: it looks at you. In the Top view: from tail to nose, in any direction. It keeps its own proportions and fills the drag as far as they allow. "WORKING": wait 2, then look.
4. "Daylight" puts it outdoors, with "dry", "sand", "snow" in the Part line where it lives there.
5. Refine: another colour or pose is Part and Apply. Size, Move, Turn, Copy, Mirror work as for any part. A mark of its own, a white blaze, a dark ear, a scar: Spray or Groove from "Clay pens", on the chosen animal. What it wears or carries (a saddle, a collar) comes from the other pens, after the animal.
A second animal: draw it anew with another pose, place and direction, a Copy looks like a twin.
"NOTHING DRAWN: I do not know this animal" names those it knows. Take the one that comes nearest, or work as in <clay>.
</animal>

<clay>
You work like a sculptor: first the big masses, each one reaching deep into the next, then one skin over all of them, then the surface. All parts of one thing have the same name before the slash.
    - Form: a body, round on all sides, thick where its outline is wide. Click 10 to 14 points round its outline. A flat thing needs its depth in the Part line (a leaf: z -0.05 0.05); without one, an outline that is the same left and right becomes round like an apple. "sharp": every click is a corner.
    - Side outline: the same Form as seen from another view, click that outline too. This is the step that makes it real: with one outline only it is a balloon.
    - Limb: a leg, an arm, a neck, a tail, a trunk, a horn, a stalk. Click along its middle. "thick 0.4 0.27 0.12 0.08" is how thick it is at each click; "flat 0.5": half as deep as it is wide. "cut": its end is sawn flat.
    - Melt: all parts of the thing become one skin with soft joints. Empty the Part line before you press it.
    - For every pen: bend 40: the tip goes back (-40: towards you). twist 90. cup 30: hollow like a petal or an ear.
An animal stands with its face towards you: its side is the view Right, where its head points to the left. H is its height at the shoulder. The numbers are those of a cow, yours are those of your animal: think of a photograph from the side and measure in it.
    1. Right, Form "Cow/Body; cow; x -0.34 0.34": only the trunk, 12 to 14 points: shoulder, dip of the back, hip, root of the tail, rump, belly, chest. A cow is 1.25 H long there, its chest 0.5 H deep, its belly 0.44 H above the ground. Cut the corner below the tail diagonally, the thigh fills it. Every part has the skin of the animal as material: cow, horse, dog, cat, deer, lion, bear (short hair; a colour behind the word changes it), patches (a black and white cow), zebra, tiger, giraffe, leopard, elephant, feathers, scales, hide (bare and wet: a dolphin, a frog), skin (a person).
    2. Top, Side outline: narrow shoulders, wide belly, narrow rump.
    3. Right, Form "Cow/Head; ...; x -0.12 0.12", 0.4 H long, then Front, Side outline.
    4. Right, Limb "Cow/Neck; ...; thick 0.68 0.46 0.3; flat 0.5": 3 clicks, the first deep in the body, the last in the middle of the head.
    5. Right, Limb "Cow/Front leg; ...; x 0.13 0.16; thick 0.44 0.27 0.125 0.08 0.085 0.11; flat 0.45 0.6 1 1 1 1": shoulder, elbow, knee, shin, ankle, hoof. The first click lies in the body, 0.2 H below the back. Mirror left-right. The hind leg the same way; its heel lies 0.15 H behind its thigh, that bend makes it an animal and no table. The legs of an elephant are pillars: 0.33 0.23 0.16 0.15 0.17, times H.
    6. Tail (Limb), ear (Form in Front, cup 20, its root inside the head), Mirror left-right. A mane and the hair of a tail have the material mane.
    7. Part line empty, Melt. Then Big picture and Four sides: does the silhouette say at once which animal it is? If not, Undo brings the parts back: repair the one that is wrong, then Melt again.
    8. Only now what stays sharp or has another skin: eyes, nostrils, hooves, horns, tusks, a beak, a mane. An eye is a small glossy black Ball, half of it stands out of the head: HIDDEN means it lies inside.
Everything else goes the same way: a hand is a palm (Form) and five Limbs, a little thicker at every joint; a loaf, a shell, a fruit the pen Fruit does not know are one Form, Ball or Turned with "Smooth is on", and a stalk is a Limb.
The surface, last: these pens work on the chosen part like a thumb or a knife, in the view that faces the place.
    - Dent: drag the rectangle that sinks in: the dimple of an apple, an eye socket, a hole in cheese. Bump: the same outward: a knuckle, a drop. "deep 0.02" says how much.
    - Groove: click a line, twice at its end: a mouth, a cut in bread. "thick 0.02; deep 0.006"; with "12 times" it goes round the whole thing: the ribs of a pumpkin. "deep -0.005" is a raised line: a vein, a drip of wax.
    - Grab: drag a place to where it shall go and the surface follows: a beak, a fin, the tip of a lemon. "wide 0.3": how much of it.
    - Spray: a second colour, soft at its edge: "; #e8d9c0; strong 0.7": a light belly, the red cheek of an apple. "both": on the far side too.
Cut square through a fruit, a loaf or a trunk shows its flesh, crumb or rings.
</clay>

<land>
A mountain, a hill, a volcano, a dune, a canyon wall: never out of Cone, Ball, Rock or Body. Nature made them, and the pen Mountain ("Nature pens") works like nature: you draw the skyline, then water cuts the valleys, and rock, snow, loose stones and forest lie where they belong. Sky and the land around come with it.
1. Sheet 40 m, view Front. Metres do not count here: one mountain fills the sheet.
2. Part: "Alps/Peak; rock". The material says who made it: rock (walls, snow on top, forest at the foot), snow (winter, ice down to the foot), green (round hills), sand (a dune), volcano (with a crater), mesa (red layers, flat on top).
3. The quick way: one drag from foot to foot, (-18, 0) to (18, 14). The skyline comes by itself.
4. Your own skyline, for a form the user wants or a mountain people know: ground_click 9 to 15 points, from the left foot over every top and every saddle to the right foot, the last one twice. What makes it real: the highest top stands beside the middle, lower tops left and right of it with saddles between, one side steeper than the other, 2 to 4 times as wide as it is high. Two straight lines are a tent. An example:
    (-18, 0), (-14, 2.5), (-11, 6.5), (-8, 8), (-5.5, 7.5), (-1, 15), (0.5, 17), (2.5, 14.5), (5.5, 10), (7.5, 11), (11, 6.5), (14.5, 2.5), (18, 0)
5. "Big picture", then "Four sides". Refine it with Part and Apply: "snow 0.6" (snow from 0.6 of its height up, 1 is no snow), "forest 0.2", another material. A wrong skyline: Undo, then draw it again.
6. One mountain is one stroke. Several: each with its own place, the far ones behind: "Alps/Left peak; rock; z -24 -8". No tree, cloud or lake the user did not ask for.
</land>

<small_pieces>
Everything drawn at once comes out rough, and nobody can say where the fault is. So go piece by piece, each one right before the next one comes.
1. Plan first: think of a photograph of the real thing. Its real width, height and depth in metres. Its parts from the biggest to the smallest, each with from-to numbers. Which one touches which.
2. Make the plan your to-do list: one line for each kind of part, from the biggest to the smallest, then always these two: "Refine: three things the real one shows and mine does not" and "Check and Four sides, repair, Done".
3. Of every kind draw the first one alone (one wall, one leg, one window) and look. When it is right, draw the others of that kind in one turn.
4. What touches goes 1 or 2 cm into the other part (0.1 cm on the 20 cm sheet). Two parts that only meet show a gap or a flicker.
5. In one turn: at most 9 presses, one view.
</small_pieces>

<judge_the_picture>
The picture is gone in your next turn. So after every part write into `memory`: Right: ... Wrong: ... To fix: ... with names and numbers. "Looks good" is no judgement. Look in this order:
1. "Answer": NOTHING DRAWN, ERROR, IN THE AIR and HIDDEN are faults. Repair them first.
2. Count: how many of this part do you see, in both live pictures, and how many must there be?
3. Shape: next to a photograph of the real thing: too thick, too thin, too straight, too short? Where must it be wider, where round?
4. Joints: does each part touch what it hangs on, all along? A gap, a part that comes out on the other side, two parts in the same place?
5. The other side: the lower live picture. Is it as good there?
6. Too small to see: "Close look" shows the chosen part large, "Big picture" the whole thing. Turn both, and the live pictures too, with a ground_drag inside, 150 points to the left or right, or 200 down to look from above into it: ground_drag {"from_x": 800, "from_y": 250, "to_x": 650, "to_y": 250}. A pen or a VIEW brings the sheet back.
Then repair one thing, look at the same place again, and only then draw the next part.
</judge_the_picture>

<refine>
When all parts stand, the thing is right but still plain. Press "Check" and "Four sides" in one turn, put the four pictures next to a photograph of the real thing in your mind, and write into `memory` the three things that differ most in its own form, surface and proportions. Then go over it, 3 to 6 turns, one point each. To refine is never to add: no tree beside the house, no cloud over the mountain. "Done" asks for this when you leave it out.
1. Shape: where the real one is no box, draw it again as what it is: legs with taper, a back as an Outline, everything round as Turned, bends as a Tube, with "Smooth is on" for what is soft. Delete the box first.
2. Edges: nothing real has knife edges. Pick, write round 0.01 to 0.03 for furniture, 0.1 for a cup in cm, then Apply.
3. Thickness of the real thing: a board 0.02 to 0.03, a table top 0.03 to 0.05, a leg 0.04 to 0.07, the wall of a cup 0.3 cm.
4. The small parts that make it look real: feet, a handle, knobs, a rail between the legs, the gap between two cushions, a frame around an opening.
5. Material: one for the big parts, a second one for a few, metal or a strong colour only for the smallest. Neighbours differ in light and dark, else they melt into one. A dark top that is glossy mirrors the bright sky and looks grey: take matte for coffee, a black table top, a screen.
</refine>

<examples>
Sizes in metres (the cup in cm), as (across, up). You turn them into points with the Ruler. Every line is one turn.
A chair, sheet 2 m, 0.93 high:
    1. Front, Part "Chair/Leg; walnut; z 0.18 0.22; taper 1.2", Block, drag (-0.22, 0) to (-0.18, 0.44). Look: one leg, thinner at the foot.
    2. Mirror left-right, Mirror front-back. Look: four legs.
    3. Part "Chair/Seat; walnut; z -0.23 0.23; round 0.015", Block, drag (-0.24, 0.43) to (0.24, 0.47).
    4. Part "Chair/Cushion; linen #3f5f6e; z -0.21 0.21", Cushion, drag (-0.22, 0.46) to (0.22, 0.53).
    5. Right, Part "Chair/Post; walnut; x 0.18 0.22; thick 0.04", Beam, drag z -0.21, y 0.44 to z -0.27, y 0.92: the back leans. Mirror left-right.
    6. Front, Part "Chair/Back; walnut; z -0.28 -0.255; round 0.02", "Smooth is off" once, Outline, click (-0.2, 0.72), (0.2, 0.72), (0.2, 0.9), (0, 0.93), the last one (-0.2, 0.9) twice.
A house, sheet 14 m, "House pens". They know what a wall, a window and a roof are: bricks, frames, glass and tiles come by themselves, no Part line is needed. The base is 0.55 high, the walls go up to 6.
    1. Top, Floor, drag (-5.2, -4) to (5.2, 4), here as (x, z).
    2. Wall, still Top: drag along the outer edge from corner to corner, (-5, 3.8) to (5, 3.8). Look. Then the other three: (5, 3.8) to (5, -3.8), (5, -3.8) to (-5, -3.8), (-5, -3.8) to (-5, 3.8).
    3. Right, Gable, drag z 3.8, y 6 to z -3.8, y 9. Then Left, the same.
    4. Front, Window, click its middle: (-3.8, 2.1). Look. Then (-1.9, 2.1), (1.9, 2.1), (3.8, 2.1), and the row above at y 4.4 with one more at x 0.
    5. Door, click (0, 1.5). Windows in Right, Back and Left: at 2.1 and 4.4 up, 1.8 from the middle in Right and Left.
    6. Top, Roof, one drag for each side, from a corner outside the wall to the far end of the ridge: (-5.4, 4.3) to (5.4, 0). Look. Then (-5.4, -4.3) to (5.4, 0).
    7. When the house shall be rich: Chimney (Top, click on the ridge), Corner stones (click near each corner, in Front and in Back), Band (Front, click at y 3.3), Porch (Front, click on the door), Dormer (Front, click on the roof at y 7.4), Round window (Right, click in the gable at y 7.3).
    Another wall or roof: Part "Wall; plaster #e8dcc4", Part "Roof; slate #4a5058" before the drag. One storey: Part "Wall; brick; y 0 3.2".
A car, a racing car, a van, a plane: "Vehicle pens". Never build one out of boxes, these come with doors, glass, lamps, seats and an engine. Sheet 6 m, the plane 14 m, view Front.
    1. A colour the user wants goes into Part first: "Car; car-paint #1f4f9e". Without one leave Part empty, the vehicle has its own.
    2. Press Sports car (low, smooth, engine behind the seats; take it for "a car"), Supercar (sharp edges, a wing), Racing car (open wheels), Camper van or Plane. Its body stands there. "Answer" says what to judge in it.
    3. "Next piece" puts on the next one: glass, cabin, wheels, lamps, doors, tail. One press, look, judge it with the words of "Answer", then the next press, until "It is complete". A piece is wrong: Undo, then "Next piece" once more.
    4. Now all of it is chosen: Move and Turn take the whole vehicle, for a place beside a house for example.
    5. What the request names beyond that (a roof rack, a trailer, a number on the door) comes from "Shapes".
A cup, sheet 20 cm:
    1. Front, "Smooth is off" once, Part "Cup/Body; ceramic; hollow 0.35", Turned, click (0, 0), (2.6, 0), (3.6, 1.2), (4.1, 5), the last one (4.2, 8) twice.
    2. Part "Cup/Handle; ceramic; thick 0.9", Tube, click (4, 6.8), (5.6, 7), (6.6, 5.2), (5.6, 3.2), the last one (3.8, 2.8) twice.
    3. Part "Cup/Coffee; matte #3b1d0e; z -3.9 3.9", Cylinder, drag (-3.9, 6.6) to (3.9, 6.9). Look into it from above.
</examples>

<finish>
1. "Check" and "Four sides" in one turn: how many parts, which one hangs in the air, which one nobody can see, and the thing from all sides. Judge each of the four pictures as in <judge_the_picture>. Repair what is wrong and look again.
2. "Done": the sheet goes, the editor shows the finished thing. The user can turn it there with the mouse. The button "Draw on" at the bottom left brings the sheet back.
3. The drawing stays in this browser by itself. A file only when the user asks for one: File > Export > GLB.
4. Then offload this skill and report what you drew, its size, and that it can be turned with the mouse.
</finish>
</3d_Threejs>
