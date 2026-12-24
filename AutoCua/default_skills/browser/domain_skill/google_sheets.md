<google_sheets>
Writing a table into Google Sheets, reading cells and changing them, all with `run_script`; checked on 2026-10-08. The grid is drawn on a canvas: cells have no DOM of their own, the clipboard is out of a script's reach (the guardrails refuse navigator.clipboard and execCommand), and `input` types into one cell only. What works is a paste EVENT of your own, carrying the whole table, into the cell the sheet has selected: one call, the whole table, formatted.

<clean_sheet>
The work is finished when the sheet looks as the person who opens it wants to find it: every name, header and number reads in full, and nothing lies on anything. The grid is a canvas, so only the screenshot shows whether it is. Put it right by `run_script` type "action" first: a script is exact and takes one call. `ground_drag` is the last option, only for what no script can move: a chart or a picture that lies on the table.
1. The figures come from another page: save them there, before you leave that page (`scratchpad` for a few, a scrape and `index` for more). Then come here and paste the whole table in one call (<the_paste>), its first cell selected by name in the same script (<moving>): a `click` on the canvas selects a cell in the middle of the screen. The calls right after the paste fit the columns, before anything else: one <widths> call for each column whose header or name the screenshot shows cut off (3.1).
2. The ToDo names the look. A line that asks only for "a table" or "a chart" is re-worded with `rewrite_todo` as soon as you are here. Example of the ToDo, then of the re-worded line:
    todo_list {"value": "Objective: the prices of the three plans in the sheet, with a chart\n- [ ] the table: every plan and price reads in full, no name or header cut off\n- [ ] the chart: it stands on empty cells, the table and the chart both read in full"}
    rewrite_todo {"line": "2", "value": "- [ ] the chart: it stands on empty cells, the table and the chart both read in full", "reason": "a new chart lands on the table"}
3. Judge the screenshot like this, once the table is in and again once the chart is in:
    1. "The names in column A are cut off: not finished. I fit the column." One `run_script` a column does it exactly: the call of <widths> 2, copied whole, with only its first statement changed to this column and its rows:
        const col = 'A', rows = 'A1:A12';
       Never drag the line between the column letters: it is a few pixels wide, and a hold beside it selects or moves cells and breaks the table.
    2. "The chart is in, but it lies on the table: not finished. I hold it by its middle and carry it to the empty cells beside the table."
        ground_drag {"from_x": 290, "from_y": 400, "to_x": 720, "to_y": 400}
    3. "There is no room for it beside or below: I pull its corner in first, then carry it."
    4. "Every name, number and bar can be read, nothing lies on anything: finished. I tick the line."
</clean_sheet>

<the_paste>
1. Select the top-left cell first: click it, or jump by name (<moving>). The paste fills down and right from it and overwrites what is there.
2. The script builds a DataTransfer, sets text/html (a <table>) and text/plain (the same cells as TSV: tabs between cells, newlines between rows), and dispatches a ClipboardEvent "paste" on document.activeElement, the hidden cell input (DIV.cell-input) that holds focus while a cell is selected. Sheets handles it as a real paste: dispatchEvent returns false, and the table lands in one go (18 rows by 11 columns in 0.2 s).
3. The look rides in text/html as inline styles on the cells: font-weight, font-style, font-size, color, background, text-align. A colspan merges cells (a title across the table). Values written as "$6,780", "30.2%" or "3,700" become numbers in that format, right-aligned, and the status bar sums them.
4. text/plain alone pastes the values without a look. Set both: text/plain is what Sheets falls back to.
5. Nothing in the paste sets a column's width: set it after the paste (<widths>). Row height follows the font and wrapped text on its own.
6. One call: build the HTML from an array of rows inside the script (example 3), never a call per row or per cell.
</the_paste>

<moving>
1. By name: the name box (#t-name-box) is a plain input and takes a value set by script with an Enter key event. A cell ("A21") moves there; a range ("A1:K18") selects it for a `delete` or a format shortcut.
    run_script {"id": 1, "type": "action", "value": "const nb = document.getElementById('t-name-box'); nb.focus(); nb.value = 'A21'; nb.dispatchEvent(new Event('input', {bubbles: true})); nb.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', keyCode: 13, bubbles: true})); return nb.value"}
2. By key (`keyboard`): the arrows move one cell, "cmd+home" goes to A1, "cmd+a" selects the data block and a second "cmd+a" the whole sheet.
3. Clear a range: select it, then "delete" takes the values and "cmd+\" the formatting.
</moving>

<check>
1. Right after the paste the name box holds the pasted range and the formula bar the top-left cell's text:
    run_script {"id": 1, "type": "action", "value": "({range: document.getElementById('t-name-box').value, cell: document.querySelector('#t-formula-bar-input').innerText.trim()})"}
2. The next screenshot shows the table. Numbers sit right-aligned when Sheets took them as numbers; a cell that stayed left-aligned is text.
3. Cell values are not in <element_tree>: the grid is a canvas. Read them as <reading> says.
</check>

<reading>
1. One cell: jump to it by name and read the formula bar, in one call. The formula bar holds the cell's own content: a number without its format (8831 for a cell drawn as $8,831), a formula as written (=C4*2).
    run_script {"id": 1, "type": "action", "value": "const nb = document.getElementById('t-name-box'); nb.focus(); nb.value = 'B8'; nb.dispatchEvent(new Event('input', {bubbles: true})); nb.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', keyCode: 13, bubbles: true})); return {cell: document.querySelector('#t-formula-bar-input').innerText.trim()}"}
    Back: {"cell": "32.3%"}
2. A range, or a cell as it is drawn: select it, then dispatch a ClipboardEvent "copy" with a DataTransfer of your own. Sheets fills it with the selection: text/plain as TSV of the values as drawn ($8,831, 30.20%), text/html as a table. The clipboard is not touched; the DataTransfer is yours to read.
    run_script {"id": 1, "type": "action", "value": "const nb = document.getElementById('t-name-box'); nb.focus(); nb.value = 'A4:D5'; nb.dispatchEvent(new Event('input', {bubbles: true})); nb.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', keyCode: 13, bubbles: true})); const dt = new DataTransfer(); const handled = !document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData: dt, bubbles: true, cancelable: true})); return {handled, text: dt.getData('text/plain')}"}
    Back: {"handled": true, "text": "Revenue ($M)\t$6,780\t$8,831\t$11,693\nYoY Revenue Growth\t-\t30.20%\t32.40%"}
3. A formula's result is only drawn: the formula bar gives the formula, the copy event gives the value ("$17,800" for =C4*2).
</reading>

<editing>
1. One cell: jump to it, then paste the new value alone, a one-cell paste. "$8,900" lands as a number with the currency format, "=C4*2" as a formula, words as text.
    run_script {"id": 1, "type": "action", "value": "const nb = document.getElementById('t-name-box'); nb.focus(); nb.value = 'C4'; nb.dispatchEvent(new Event('input', {bubbles: true})); nb.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', keyCode: 13, bubbles: true})); const dt = new DataTransfer(); dt.setData('text/plain', '$8,900'); return !document.activeElement.dispatchEvent(new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true}))"}
    Back: true; the formula bar then read 8900. The same call with '$8,831' put the old value back.
2. Several cells: a TSV block pasted at the top-left cell (<the_paste>). To empty cells: select them, then `keyboard` "delete".
3. Read every edit back (<reading>) or see it on the next screenshot before you report it.
</editing>

<widths>
1. Sheets' own fit (a double-click on the header border, or Resize column > Fit to data) takes the WIDEST cell of the column, merged titles included: with the title merged across the table, column A came out 1110 px. Use it only on columns without merged cells (the number columns).
2. The label column fits when it is as wide as the longest text that STARTS in it: its plain cells and its left-aligned merged section headings, centered or right-aligned merged titles skipped, plus 8 px (Sheets' own padding). The call below reads the column by a copy event (each cell with its font), measures the texts, and types the width into the Resize column dialog from the header's context menu. One call per column (`col`, `rows`); it gave 489 px where the sheet's fit by hand gave 487.
    run_script {"id": 1, "type": "action", "value": "const col = 'A', rows = 'A1:A60'; const nb = document.getElementById('t-name-box'); const go = (r) => { nb.focus(); nb.value = r; nb.dispatchEvent(new Event('input', {bubbles: true})); nb.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', keyCode: 13, bubbles: true})); }; const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); const until = async (f) => { for (let i = 0; i < 20; i++) { const e = f(); if (e) return e; await sleep(100); } return null; }; const ev = (el, t, x, y, b = 0) => el.dispatchEvent(new MouseEvent(t, {bubbles: true, cancelable: true, clientX: x, clientY: y, button: b, buttons: t === 'mousedown' ? (b === 2 ? 2 : 1) : 0, view: window})); const click = (el) => { const r = el.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; ev(el, 'mousedown', x, y); ev(el, 'mouseup', x, y); ev(el, 'click', x, y); };\ngo(rows); const dt = new DataTransfer(); document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData: dt, bubbles: true, cancelable: true}));\nconst ctx = document.createElement('canvas').getContext('2d'); let best = 0, text = '', plain = 0, row = 0;\nfor (const m of dt.getData('text/html').matchAll(/<tr[^>]*>\\s*<t[dh]([^>]*)>([\\s\\S]*?)<\\/t[dh]>/gi)) { row++; const st = (m[1].match(/style=\"([^\"]*)\"/) || [])[1] || ''; const p = (k, d) => ((st.match(new RegExp(k + ':\\\\s*([^;]+)')) || [])[1] || d).trim(); const merged = /colspan=/.test(m[1]); if (merged && p('text-align', 'left') !== 'left') continue; if (!merged && !plain) plain = row; const t = m[2].replace(/<[^>]+>/g, '').replace(/&amp;/g, '&').replace(/&nbsp;/g, ' ').trim(); if (!t) continue; const fs = p('font-size', '10pt'); ctx.font = `${p('font-weight', 'normal')} ${fs.endsWith('px') ? parseFloat(fs) : parseFloat(fs) * 4 / 3}px ${p('font-family', 'Arial')}`; const w = ctx.measureText(t).width; if (w > best) { best = w; text = t; } }\nconst px = Math.ceil(best) + 8; go(col + plain); const a = document.querySelector('.active-cell-border').getBoundingClientRect(), h = document.getElementById('0-column-headers-background').getBoundingClientRect(), x = a.x + 15, y = h.y + h.height / 2, hd = document.elementFromPoint(x, y);\nev(hd, 'mousedown', x, y, 2); ev(hd, 'mouseup', x, y, 2); ev(hd, 'contextmenu', x, y, 2);\nclick(await until(() => [...document.querySelectorAll('.goog-menuitem')].find((e) => e.offsetParent && /^resize column/i.test(e.innerText))));\nconst dlg = await until(() => [...document.querySelectorAll('.modal-dialog')].find((e) => e.offsetParent && /resize column/i.test(e.innerText)));\nconst inp = dlg.querySelector('input:not([type=radio])'); inp.value = String(px); inp.dispatchEvent(new Event('input', {bubbles: true}));\nclick([...dlg.querySelectorAll('button')].find((e) => /^ok$/i.test(e.innerText.trim()))); await sleep(300); go(col + plain);\nreturn {col, px, text, width: Math.round(document.querySelector('.active-cell-border').getBoundingClientRect().width)};"}
    Back: {"col": "A", "px": 489, "text": "1. INCOME STATEMENT HIGHLIGHTS ($ in millions except per share)", "width": 491}
3. Rows need nothing: their height follows the font and wrapped text. The row header has the same menu (Resize row) when one must change.
</widths>

<examples>
Each example is the call and what came back, run on 2026-10-08.
1. Values only, as TSV, into the selected cell.
    run_script {"id": 1, "type": "action", "value": "const dt = new DataTransfer(); dt.setData('text/plain', 'Metric\\tFY 2023\\tFY 2024\\nRevenue ($M)\\t33723\\t39001\\nNet income ($M)\\t5408\\t8712'); const ev = new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true}); const t = document.activeElement; const ok = t.dispatchEvent(ev); return {target: t.tagName + '.' + t.className, dispatched: ok, prevented: ev.defaultPrevented}"}
    Back: {"dispatched": false, "prevented": true}; the name box read A1:C3 and the formula bar "Metric"; the numbers sat right-aligned.
2. A styled block: a dark header with bold white text, currency and percent cells, an italic label.
    run_script {"id": 1, "type": "action", "value": "const html = \"<table><tr><th style='background:#1f4e79;color:#fff;font-weight:bold;text-align:left'>Metric</th><th style='background:#1f4e79;color:#fff;font-weight:bold'>FY 2023</th><th style='background:#1f4e79;color:#fff;font-weight:bold'>FY 2024</th></tr><tr><td>Revenue</td><td style='text-align:right'>$33,723</td><td style='text-align:right'>$39,001</td></tr><tr><td>YoY growth</td><td style='text-align:right'>6.7%</td><td style='text-align:right'>15.7%</td></tr><tr><td style='font-style:italic'>Net income</td><td>5408</td><td>8712</td></tr></table>\"; const dt = new DataTransfer(); dt.setData('text/html', html); dt.setData('text/plain', 'Metric\\tFY 2023\\tFY 2024\\nRevenue\\t$33,723\\t$39,001\\nYoY growth\\t6.7%\\t15.7%\\nNet income\\t5408\\t8712'); const ev = new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true}); return {handled: !document.activeElement.dispatchEvent(ev)}"}
    Back: {"handled": true}; the name box read F14:H17; "$33,723" became the number 33723 in the formula bar, and the status bar summed the block to $86,844.
3. A report in one paste: a merged title row (colspan), a dark header, bold labels, alternating row fill, built from an array of rows in the script.
    run_script {"id": 1, "type": "action", "value": "const rows = [['Metric', 'FY 2022', 'FY 2023', 'FY 2024'], ['Revenue ($M)', '$31,615', '$33,723', '$39,001'], ['Operating margin', '17.8%', '20.6%', '26.7%'], ['Paid memberships (M)', '230.8', '260.3', '301.6']]; const head = 'background:#1f4e79;color:#ffffff;font-weight:bold;text-align:center'; const cell = (c, i, r) => `<td style=\"${r % 2 ? 'background:#eef3f8;' : ''}${i ? 'text-align:right' : 'font-weight:bold'}\">${c}</td>`; const html = `<table><tr><td colspan=\"${rows[0].length}\" style=\"font-weight:bold;font-size:14pt\">Netflix - three years at a glance</td></tr>` + '<tr>' + rows[0].map(c => `<th style=\"${head}\">${c}</th>`).join('') + '</tr>' + rows.slice(1).map((r, n) => '<tr>' + r.map((c, i) => cell(c, i, n)).join('') + '</tr>').join('') + '</table>'; const plain = 'Netflix - three years at a glance\\n' + rows.map(r => r.join('\\t')).join('\\n'); const dt = new DataTransfer(); dt.setData('text/html', html); dt.setData('text/plain', plain); const ev = new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true}); const handled = !document.activeElement.dispatchEvent(ev); return {handled, range: document.getElementById('t-name-box').value};"}
    Back: {"handled": true, "range": "A21:D25"} in 0.4 s; C23 read 33723. The same script with 15 metrics by 10 years pasted A1:K18 in 0.2 s.
</examples>
</google_sheets>
