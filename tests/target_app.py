"""نافئة تجريبية بحقل نصي — هدف اختبار اللصق التلقائي للوحة الصوتية.

    python tests/target_app.py
"""

import tkinter as tk

root = tk.Tk()
root.title("هدف الاختبار")
root.geometry("560x320+60+60")
root.configure(bg="#f2f4f8")

tk.Label(
    root, text="حقل نصي — سيُلصق هنا نص الإملاء عند انتهاء الاختبار:",
    font=("Segoe UI", 11), bg="#f2f4f8", anchor="e",
).pack(fill="x", padx=12, pady=(12, 4))

text = tk.Text(root, font=("Segoe UI", 17), wrap="word", width=44, height=7,
               relief="solid", bd=1)
text.pack(fill="both", expand=True, padx=12, pady=(0, 12))
text.focus_set()

root.mainloop()
