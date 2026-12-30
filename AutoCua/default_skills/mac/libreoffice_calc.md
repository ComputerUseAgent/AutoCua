This is additional domain knowledge to work efficiently (use it wisely).
<additional_knowledge>
1. Visual Focus and Navigation
    1.1. Use pure vision to understand where the focus cell is located in the canvas.
    1.2. The focus can be brought to cell A1 by finding the element with type="edit" (check the element ID using vision), inserting the value "A1", and sending 'Enter' at the same time.
    1.3. Alternative method: Use the shortcut 'Ctrl + Home'.
    1.4 Eg: [input {"id": 24, "value": "A1"}, hotkey {"value": "enter"}, typewrite {"value": "name"}, hotkey {"value": "tab"}]
2. Data Insertion Strategy
    2.1. Always prefer inserting data row by row.
    2.2. You can insert a value using typewrite, move to the right using the 'Tab', and then jump to the next row's initial 'A' column by sending 'Enter'.
3. Using `ground_click` for Editing
    3.1. The text inside the canvas has no [id]. When you need to edit a specific existing value, click it at its point in the image with `ground_click`.
    3.2. You can edit a cell by performing a triple-click at its point (`clicks` 3), and then using typewrite. This will override the existing text.
    3.3. To copy the entire dataset at once, use 'Ctrl + A'.
4. Overriding an Entire Row
    4.1. First, navigate to the precise row (e.g., cell Ax) by visually locating the edit box, entering the target cell number, and sending 'Enter'.
    4.2. Use the shortcut 'Ctrl + End' to automatically select the whole row pared with typewrite + tab to insert the new values and override the selected row .
5. Avoid Unnecessary Clicks
    5.1. Do not perform any unnecessary `left_click` on elements (like menu items) before inserting data.
    5.2. Stick to using `typewrite` and the 'Tab' key when you are already on the desired cell.
    5.3. Unnecessary clicks create uncertainty regarding whether the text will be inserted in the correct place.
</additional_knowledge>