"""Makes rules.txt: random repeat rules and their dates according to python-dateutil. Run: python3 rules.py > rules.txt"""
import random
from datetime import datetime, timedelta
from dateutil.rrule import rrulestr
R = random.Random(7)
D = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
some = lambda xs, n: ",".join(map(str, R.sample(xs, R.randint(1, n))))
for _ in range(1500):
    s = datetime(2020, 1, 1, 9, 30) + timedelta(days=R.randrange(1500))
    f = R.choice(["DAILY", "WEEKLY", "WEEKLY", "MONTHLY", "MONTHLY", "YEARLY"])
    r = f"FREQ={f}"
    if R.random() < .5: r += f";INTERVAL={R.randint(2, 5)}"
    if f in ("DAILY", "WEEKLY"):
        if R.random() < .6: r += ";BYDAY=" + some(D, 4)
        if R.random() < .2: r += ";BYMONTH=" + some(range(1, 13), 4)
        if R.random() < .3: r += ";WKST=" + R.choice(["SU", "MO"])
    else:
        k = R.random()
        if f == "YEARLY" and k < .7: r += ";BYMONTH=" + some(range(1, 13), 3)
        k = R.random()
        if k < .35: r += ";BYDAY=" + some([str(n) + d for n in (1, 2, 3, 4, -1, -2) for d in D], 3)
        elif k < .5: r += ";BYDAY=" + some(D, 5) + ";BYSETPOS=" + some([1, 2, -1], 2)
        elif k < .75: r += ";BYMONTHDAY=" + some([1, 13, 15, 28, 30, 31, -1, -3], 3)
        elif k < .85: r += ";BYMONTHDAY=13;BYDAY=FR"
    if (k := R.random()) < .3: r += f";COUNT={R.randint(1, 40)}"
    elif k < .5: r += ";UNTIL=" + (s + timedelta(days=R.randrange(900))).strftime("%Y%m%dT%H%M%SZ")
    a = s + timedelta(days=R.randrange(-20, 1200)); b = a + timedelta(days=R.choice([7, 42, 300]))
    got = rrulestr(r.replace("Z", ""), dtstart=s).between(a, b, inc=True)
    t = lambda d: d.strftime("%Y%m%dT%H%M%S")
    print(t(s), r, t(a), t(b), ",".join(d.strftime("%Y%m%d") for d in got), sep="|")
