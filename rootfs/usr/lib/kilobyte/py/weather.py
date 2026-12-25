#!/usr/bin/python3
"""The weather for Megabyte's Weather window.

    weather.py find WORDS     places of that name: NAME<TAB>REGION<TAB>LAT<TAB>LON
    weather.py here           where this computer seems to be (or the place set
                              for the desktop's tile), the same way
    weather.py at LAT LON     now, the next hours and days (see below)

Lines of "at", with tabs between; temperatures in °C, wind in km/h:
    NOW  time temp feels humidity wind from gusts pressure clouds code day rain air
    HOUR time temp chance rain code wind day uv
    DAY  date code max min sunrise sunset rain chance wind uv
    FROM who it comes from
    OLD  minutes: it could not be asked, this is from then
Codes are the WMO's. Nothing but the place is sent. Open-Meteo (open-meteo.com,
CC BY 4.0) is asked first, wttr.in if that cannot be reached.
"""
import json
import os
import sys
import time
import urllib.parse
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import feeds  # noqa: E402

CACHE = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "kilobyte", "weather")
CONF = os.path.join(os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config")), "kilobyte")
FRESH = 15 * 60
NOW = ("temperature_2m apparent_temperature relative_humidity_2m wind_speed_10m wind_direction_10m wind_gusts_10m "
       "pressure_msl cloud_cover weather_code is_day precipitation").split()
HOUR = "temperature_2m precipitation_probability precipitation weather_code wind_speed_10m is_day uv_index".split()
DAY = ("weather_code temperature_2m_max temperature_2m_min sunrise sunset precipitation_sum "
       "precipitation_probability_max wind_speed_10m_max uv_index_max").split()
# wttr.in's codes in those of the WMO
WMO = {113: 0, 116: 2, 119: 3, 122: 3, 143: 45, 248: 45, 260: 48, 176: 61, 263: 51, 266: 51, 293: 61, 296: 61, 299: 63,
       302: 63, 305: 65, 308: 65, 356: 81, 359: 82, 281: 56, 284: 57, 311: 66, 314: 67, 182: 67, 185: 67, 317: 67,
       320: 67, 362: 67, 365: 67, 179: 71, 227: 71, 323: 71, 326: 71, 329: 73, 332: 73, 230: 75, 335: 75, 338: 75,
       371: 86, 368: 85, 350: 77, 374: 77, 377: 77, 353: 80, 200: 95, 386: 95, 389: 95, 392: 95, 395: 95}


def ask(url, seconds=12):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (Kilobyte Weather)"})
    with feeds.patient(req, seconds) as r:
        return json.load(r)


def show(*values):
    return "\t".join("" if v is None else str(v) for v in values)


def meteo(lat, lon):
    q = {"latitude": lat, "longitude": lon, "timezone": "auto", "forecast_days": 8,
         "current": ",".join(NOW), "hourly": ",".join(HOUR), "daily": ",".join(DAY)}
    d = ask("https://api.open-meteo.com/v1/forecast?" + urllib.parse.urlencode(q))
    air = None
    try:
        a = ask("https://air-quality-api.open-meteo.com/v1/air-quality?" + urllib.parse.urlencode(
            {"latitude": lat, "longitude": lon, "current": "european_aqi"}), 6)
        air = a["current"]["european_aqi"]
    except (OSError, ValueError, KeyError):
        pass
    now, hours, days = d["current"], d["hourly"], d["daily"]
    out = [show("NOW", now["time"], *(now.get(k) for k in NOW), air)]
    out += [show("HOUR", t, *(hours[k][i] for k in HOUR)) for i, t in enumerate(hours["time"])]
    out += [show("DAY", t, *(days[k][i] for k in DAY)) for i, t in enumerate(days["time"])]
    return out + [show("FROM", "Open-Meteo.com")]


def wttr(place):
    d = ask("https://wttr.in/%s?format=j1" % urllib.parse.quote(place))
    c = d["current_condition"][0]
    code = lambda v: WMO.get(int(v), 3)

    def clock(day, text):                          # "07:43 AM"
        try:
            return day + "T" + time.strftime("%H:%M", time.strptime(text.strip(), "%I:%M %p"))
        except ValueError:
            return ""
    hours, days = [], []
    for w in d["weather"]:
        a = w["astronomy"][0]
        up, down = clock(w["date"], a["sunrise"]), clock(w["date"], a["sunset"])
        h = w["hourly"]
        for x in h:
            t = "%sT%02d:00" % (w["date"], int(x["time"]) // 100)
            hours.append(show("HOUR", t, x["tempC"], x["chanceofrain"], x["precipMM"], code(x["weatherCode"]), x["windspeedKmph"],
                              int(up <= t <= down), x["uvIndex"]))
        noon = h[len(h) // 2]
        days.append(show("DAY", w["date"], code(noon["weatherCode"]), w["maxtempC"], w["mintempC"], up, down,
                         round(sum(float(x["precipMM"]) for x in h), 1), max(int(x["chanceofrain"]) for x in h),
                         max(int(x["windspeedKmph"]) for x in h), w["uvIndex"]))
    t = clock(d["weather"][0]["date"], c.get("localObsDateTime", "").split(" ", 1)[-1]) or time.strftime("%Y-%m-%dT%H:%M")
    first = days[0].split("\t")
    now = show("NOW", t, c["temp_C"], c["FeelsLikeC"], c["humidity"], c["windspeedKmph"], c["winddirDegree"], None, c["pressure"],
               c["cloudcover"], code(c["weatherCode"]), int(first[5] <= t <= first[6]), c["precipMM"], None)
    return [now, *hours, *days, show("FROM", "wttr.in")], d


def at(lat, lon):
    os.makedirs(CACHE, exist_ok=True)
    path = os.path.join(CACHE, "%.2f_%.2f" % (float(lat), float(lon)))
    try:
        age = time.time() - os.path.getmtime(path)
    except OSError:
        age = None
    if age is None or age > FRESH:
        out = None
        for way in (lambda: meteo(lat, lon), lambda: wttr("%s,%s" % (lat, lon))[0]):
            try:
                out = way()
                break
            except (OSError, ValueError, KeyError, IndexError):
                continue
        if out:
            with open(path + ".new", "w") as f:
                f.write("\n".join(out) + "\n")
            os.replace(path + ".new", path)
            age = 0
        elif age is None:
            sys.exit("The weather cannot be had right now. Is the computer connected to the Internet?")
        else:
            print(show("OLD", int(age // 60)))
    with open(path) as f:
        sys.stdout.write(f.read())


def find(words):
    d = ask("https://geocoding-api.open-meteo.com/v1/search?" + urllib.parse.urlencode({"name": words, "count": 12, "language": "en"}))
    for p in d.get("results") or []:
        region = ", ".join(x for x in (p.get("admin1"), p.get("country")) if x and x != p["name"])
        print(show(p["name"], region, round(p["latitude"], 3), round(p["longitude"], 3)))


def here():
    try:
        with open(os.path.join(CONF, "tiles-city")) as f:
            city = f.read().strip()
    except OSError:
        city = ""
    a = wttr(city)[1]["nearest_area"][0]
    name = lambda k: (a.get(k) or [{}])[0].get("value", "").strip()
    print(show(city or name("areaName"), ", ".join(x for x in (name("region"), name("country")) if x), a["latitude"], a["longitude"]))


if __name__ == "__main__":
    args = sys.argv[1:]
    try:
        if args[:1] == ["find"] and len(args) == 2:
            find(args[1])
        elif args == ["here"]:
            here()
        elif args[:1] == ["at"] and len(args) == 3:
            at(args[1], args[2])
        else:
            sys.exit(__doc__)
    except (OSError, ValueError, KeyError, IndexError):
        sys.exit("The weather service cannot be reached. Is the computer connected to the Internet?")
