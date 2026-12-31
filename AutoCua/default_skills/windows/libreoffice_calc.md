This is additional domain knowledge to work efficiently (use it wisely).
<additional_knowledge>
1. Visual Focus and Navigation
    1.1. Use pure vision to understand where the focus cell is located in the canvas.
    1.2. The focus can be brought to cell A1 by finding the element with type="edit" (check the element ID using vision), inserting the value "A1", and sending 'Enter' at the same time.
    1.3. Alternative method: Use the shortcut 'Ctrl + Home'.
    1.4 Eg: [input {"id": 24, "text": "A1"}, hotkey {"value": "enter"}, typewrite {"text": "name"}, hotkey {"value": "tab"}]
2. Data Insertion Strategy
    2.1. Always prefer inserting data row by row.
    2.2. You can insert a value using typewrite, move to the right using the 'Tab', and then jump to the next row's initial 'A' column by sending 'Enter'.
3. Editing an Existing Value
    3.1. The text inside the canvas has no element ID. To edit a specific existing value, read its cell in the image (column letter and row number) and bring the focus there as in 1.2, with that cell in place of A1.
    3.2. Then use typewrite. This will override the existing text.
    3.3. To copy the entire dataset at once, use 'Ctrl + A'.
4. Overriding an Entire Row
    4.1. First, navigate to the precise row (e.g., cell Ax) by visually locating the edit box, entering the target cell number, and sending 'Enter'.
    4.2. Use the shortcut 'Ctrl + End' to automatically select the whole row pared with typewrite + tab to insert the new values and override the selected row .
5. Avoid Unnecessary Clicks
    5.1. Do not perform any unnecessary `left_click` on elements (like menu items) before inserting data.
    5.2. Stick to using `typewrite` and the 'Tab' key when you are already on the desired cell.
    5.3. Unnecessary clicks create uncertainty regarding whether the text will be inserted in the correct place.
</additional_knowledge>