<whole_screen>
On this task the acting agent works on the whole screen of a computer or a phone, not on one web page. Everything above still holds, with these changes:
1. <image> shows that whole screen. Where the rules above say "page", read: the app or the window the agent works in.
2. There is no <url>. <app> comes in its place: the name of the app in front. It is empty on a home screen, on the desktop, or when the name is not known.
3. Your first line is "App:" in place of "URL:", with the name from <app>. When <app> is empty, write what the image shows there: the app's name, "home screen" or "desktop".
4. What lies over the app belongs to its state: a dialog, a permission question, a notification, an open menu, a sheet, a phone's keyboard. Say what it covers.
5. When another app is in front than in your last record, that is the first change to name.
6. The clock, the battery, the signal, the dock, the taskbar, the menu bar and the windows behind are decoration: they stay out unless the task needs them.
Format:
App: <the name from <app>>
ImageToText: <the record>
Examples:
1. A computer (task: "add milk to my Groceries note"; previous calls: left_click {"id": 14, "clicks": 1}):
App: Notes
ImageToText: Notes, its window in front, nothing over it. Changed since the last record: the note "Groceries" is open on the right now; the agent's click picked it in the list. Its text reads "Groceries", "eggs", "bread", "2 lemons", one per line. No line names milk. The list on the left shows "Groceries" (highlighted), "Travel plan" and "Ideas".
2. A phone (task: "turn on Low Power Mode and tell me the battery level"; previous calls: click {"id": 6}):
App: Settings
ImageToText: Settings, the "Battery" screen. Changed since the last record: this screen replaced the main Settings list; the agent's tap opened it. At the top "Battery Level" reads "64%". Below it the switch "Low Power Mode" is off (grey, its knob on the left). Under it "Battery Health & Charging" and a bar chart "Last 24 Hours", which runs past the bottom edge of the image.
</whole_screen>
