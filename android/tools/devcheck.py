"""KakaoAntiAD Android 실기기 점검 도구 (adb).

사용자 폰에서 시험 앱을 설치·켜기·되돌리기 하고, 덮개가 광고 칸을 제대로 가리는지 잰다.
docs/ARCHITECTURE.md §6.3 '시험 완료 기준'을 재는 데 쓴다. 카톡 업데이트 뒤 재확인에도 쓴다.

안전 규칙 (사용자 폰이다)
- 화면을 누르지(tap) 않는다. 입력은 목록 스와이프와 홈 키뿐이다.
- 스와이프 직전마다 앞에 있는 앱이 카톡인지, 스와이프할 세로줄에 카톡 말고 다른 창(PIP·대화 버블·
  팝업 등)이 걸리지 않는지 확인한다. 걸리면 중단한다.
- 전체 화면 캡처를 파일로 남기지 않는다. 메모리에서 덮개 영역의 색만 센다.
- uiautomator를 쓰지 않는다(접근성 서비스를 잠시 끊을 수 있고, 채팅 미리보기를 파일로 남긴다).
- 폰의 로그를 지우지 않는다(logcat -c 대신 시작 시각 이후만 읽는다).
- 접근성 설정은 바꾸기 전에 원래 값을 저장소 밖(%LOCALAPPDATA%\\KakaoAntiAD-devcheck)에 기기별로 저장하고,
  restore로 되돌린다. 값은 셸 따옴표로 감싸 넘기고, 쓴 뒤 다시 읽어 확인한다.

사용법 (android/ 에서, Python 3.9+, 표준 라이브러리만)
  python tools/devcheck.py status            연결·버전·설정·앞에 있는 앱·보이는 창·덮개 창
  python tools/devcheck.py backup            접근성 설정 원래 값 저장(이미 있으면 덮어쓰지 않음)
  python tools/devcheck.py install           디버그 APK 설치
  python tools/devcheck.py enable            서비스 켜기(기존 서비스 목록에 덧붙임, backup 필요)
  python tools/devcheck.py check             [기준 1] 덮개 위치와 덮개 영역 색 확인
  python tools/devcheck.py scroll [--mode follow|event-only] [--count N] [--duration MS]
                                             [기준 2] 스크롤 따라가기 통계와 카톡 프레임 지연
  python tools/devcheck.py leave             [기준 4] 홈으로 나갔다 돌아올 때 덮개가 걷히고 돌아오는지
  python tools/devcheck.py cpu               [기준 5] CPU 사용
  python tools/devcheck.py restore [--exact | --remove-only] [--uninstall]
                                             접근성 설정 되돌리기, 원하면 앱 삭제
기준 3(터치)·6(시스템 창)은 사람이 직접 만져 보고 판단한다.

adb 경로: 환경 변수 ADB, 없으면 %ANDROID_HOME% 또는 %LOCALAPPDATA%\\Android\\Sdk 의 platform-tools.
여러 기기가 연결돼 있으면 ANDROID_SERIAL로 고른다.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import struct
import subprocess
import sys
import time
from pathlib import Path

PKG = "io.github.bluecube97.kakaoantiad"
SERVICE = f"{PKG}/.AdCoverService"
SERVICE_LONG = f"{PKG}/{PKG}.AdCoverService"
KAKAO = "com.kakao.talk"
COVER_TITLE = "KakaoAntiAD cover"
DEBUG_ACTION = f"{PKG}.DEBUG"
COVER_COLORS = {(0xFF, 0xFF, 0xFF): "밝은 모드 덮개", (0x12, 0x12, 0x12): "밤 모드 덮개"}

ANDROID_DIR = Path(__file__).resolve().parent.parent
APK = ANDROID_DIR / "app" / "build" / "outputs" / "apk" / "debug" / "app-debug.apk"
# 원래 설정의 유일한 사본이므로 build 폴더 정리나 git clean에 지워지지 않게 저장소 밖에 둔다.
STATE_DIR = Path(os.environ.get("LOCALAPPDATA") or (Path.home() / ".local" / "state")) / "KakaoAntiAD-devcheck"
ENABLED = "enabled_accessibility_services"
A11Y_ON = "accessibility_enabled"

RECT_RE = re.compile(r"\[(-?\d+),(-?\d+)-(-?\d+),(-?\d+)\]")
FRAME_RE = re.compile(r"(?<![A-Za-z])m?[Ff]rame=\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]")
PINNED_RE = re.compile(r"mWindowingMode=pinned.*?mBounds=Rect\((-?\d+), (-?\d+) - (-?\d+), (-?\d+)\)")


# ---------------------------------------------------------------- adb

def adb_path() -> str:
    if os.environ.get("ADB"):
        return os.environ["ADB"]
    sdk = os.environ.get("ANDROID_HOME") or os.path.join(os.environ.get("LOCALAPPDATA", ""), "Android", "Sdk")
    exe = "adb.exe" if os.name == "nt" else "adb"
    return os.path.join(sdk, "platform-tools", exe)


def adb(*args: str, binary: bool = False, check: bool = True, timeout: float = 60):
    out = subprocess.run([adb_path(), *args], capture_output=True, timeout=timeout)
    if check and out.returncode != 0:
        err = out.stderr.decode("utf-8", "replace").strip()
        die(f"adb {' '.join(args[:3])} 실패: {err}")
    return out.stdout if binary else out.stdout.decode("utf-8", "replace")


def sh(cmd: str, **kw) -> str:
    """기기 셸에서 실행한다. cmd는 기기의 sh가 해석하므로 값은 shlex.quote로 감싼다."""
    return adb("shell", cmd, **kw)


def die(msg: str, code: int = 1):
    print(f"중단: {msg}")
    sys.exit(code)


def require_device():
    lines = [l for l in adb("devices").splitlines()[1:] if l.strip()]
    ready = [l for l in lines if l.endswith("\tdevice")]
    if not ready:
        die("연결된 기기가 없습니다(USB 연결·USB 디버깅 허용·잠금 해제를 확인하세요). " + "; ".join(lines))
    if len(ready) > 1 and not os.environ.get("ANDROID_SERIAL"):
        die("기기가 여러 대입니다. ANDROID_SERIAL로 고르세요: " + ", ".join(l.split()[0] for l in ready))


def device_now() -> str:
    """기기 시각(logcat -t 형식 'sssss.mmm'). 이 시각 이후의 로그만 읽는 데 쓴다."""
    return sh("date +%s").strip() + ".000"


# ---------------------------------------------------------------- 접근성 설정

def norm(v: str) -> str:
    v = v.strip()
    return "null" if v in ("", "null") else v


def services(value: str) -> list[str]:
    value = norm(value)
    return [] if value == "null" else [s for s in value.split(":") if s]


def without_ours(value: str) -> str:
    rest = [s for s in services(value) if s not in (SERVICE, SERVICE_LONG)]
    return ":".join(rest) or "null"


def get_setting(key: str) -> str:
    return norm(sh(f"settings get secure {key}"))


def put_setting(key: str, value: str):
    """값을 쓰고 다시 읽어 확인한다. 'null'이면 지운다."""
    value = norm(value)
    if value == "null":
        sh(f"settings delete secure {key}")
    else:
        sh(f"settings put secure {key} {shlex.quote(value)}")
    got = get_setting(key)
    if got != value:
        die(f"{key}를 '{value}'(으)로 썼는데 '{got}'(으)로 읽힙니다. 직접 확인하세요.")


def backup_path() -> Path:
    serial = re.sub(r"[^A-Za-z0-9_.-]", "_", adb("get-serialno").strip()) or "device"
    return STATE_DIR / f"a11y-backup-{serial}.json"


# ---------------------------------------------------------------- 화면 상태

def foreground() -> str:
    """입력 포커스를 가진 창의 패키지(잠금 화면·알림창이면 시스템 UI 창 이름)."""
    out = sh("dumpsys window | grep -E 'mCurrentFocus|mFocusedWindow'")
    m = re.search(r"Window\{\S+ \S+ ([^/}\s]+)", out)
    return m.group(1) if m else ""


def require_kakao_front():
    fg = foreground()
    if fg != KAKAO:
        die(f"앞에 있는 앱이 카톡이 아닙니다({fg or '알 수 없음'}). 카톡 채팅 탭을 열어 두고 다시 실행하세요.", 2)


def windows_dump() -> list[dict]:
    """dumpsys window windows의 창들: 제목, 소유 패키지, 위치, 보임, 터치 받음, PIP 영역."""
    wins: list[dict] = []
    cur = None
    for line in sh("dumpsys window windows").splitlines():
        m = re.match(r"\s*Window #\d+ Window\{\S+ \S+ (.*)\}:\s*$", line)
        if m:
            cur = {"title": m.group(1), "package": "", "frame": None, "visible": True, "touchable": True, "pinned": None}
            wins.append(cur)
            continue
        if cur is None:
            continue
        p = re.search(r"\bpackage=(\S+)", line)
        if p and not cur["package"]:
            cur["package"] = p.group(1)
        f = FRAME_RE.search(line)
        if f and cur["frame"] is None:
            cur["frame"] = tuple(map(int, f.groups()))
        if re.search(r"isVisible=false|isOnScreen=false|mHasSurface=false|mViewVisibility=0x[48]\b", line):
            cur["visible"] = False
        if re.search(r"\bfl=.*\bNOT_TOUCHABLE\b", line):
            cur["touchable"] = False
        q = PINNED_RE.search(line)
        if q:
            cur["pinned"] = tuple(map(int, q.groups()))
    return wins


def pip_rects() -> list[tuple[int, int, int, int]]:
    return sorted({w["pinned"] for w in windows_dump() if w["pinned"]})


def cover_windows() -> list[tuple[int, int, int, int]]:
    """덮개 창들의 화면 위치(dumpsys window의 frame)."""
    return [w["frame"] for w in windows_dump() if w["title"] == COVER_TITLE and w["frame"] and w["visible"]]


def blockers(x: int, top: int, bottom: int, margin: int = 60) -> list[dict]:
    """세로줄 x의 top~bottom 구간에 걸친, 카톡 본 화면·내 덮개가 아닌 보이는 창들.

    창 순서(위층/아래층)는 쓰지 않는다. 카톡이 앞에 있으면 런처·배경화면은 보이지 않으므로,
    보이고 터치를 받는 다른 창이 걸리면 카톡보다 위에 있다고 보고 스와이프하지 않는다.
    """
    out = []
    for w in windows_dump():
        if not (w["visible"] and w["touchable"] and w["frame"]):
            continue
        if w["title"] == COVER_TITLE or w["title"].startswith(KAKAO + "/"):
            continue
        l, t, r, b = w["frame"]
        if l - margin <= x <= r + margin and t <= bottom and b >= top:
            out.append(w)
    return out


def screen_size() -> tuple[int, int]:
    m = re.search(r"(\d+)x(\d+)", sh("wm size | tail -n 1"))
    return (int(m.group(1)), int(m.group(2))) if m else (1080, 2340)


def screencap_raw():
    """(폭, 높이, RGBA 바이트). 파일로 저장하지 않는다."""
    data = adb("exec-out", "screencap", binary=True)
    w, h = struct.unpack_from("<II", data, 0)
    header = len(data) - w * h * 4
    if header not in (12, 16):
        die(f"screencap 형식을 알 수 없습니다(헤더 {header}바이트)")
    return w, h, memoryview(data)[header:]


def region_colors(w: int, h: int, pixels, rect) -> tuple[tuple[int, int, int], float, int]:
    """영역에서 가장 많은 색, 그 비율, 픽셀 수."""
    l, t, r, b = rect
    counts: dict[tuple[int, int, int], int] = {}
    n = 0
    for y in range(max(t, 0), min(b, h)):
        row = (y * w) * 4
        for x in range(max(l, 0), min(r, w)):
            i = row + x * 4
            c = (pixels[i], pixels[i + 1], pixels[i + 2])
            counts[c] = counts.get(c, 0) + 1
            n += 1
    if n == 0:
        return (0, 0, 0), 0.0, 0
    color, k = max(counts.items(), key=lambda kv: kv[1])
    return color, k / n, n


def our_logs(since: str | None = None, fmt: str = "brief") -> list[str]:
    args = ["logcat", "-d", "-v", fmt]
    if since:
        args += ["-t", since]
    return adb(*args, "-s", "KakaoAntiAD:V").splitlines()


def log_msg(line: str) -> str:
    """logcat brief 줄 'I/KakaoAntiAD( 123): 메시지'에서 메시지만."""
    return line.split("): ", 1)[-1]


def parse_rects(s: str) -> list[tuple[int, int, int, int]]:
    return [tuple(map(int, m.groups())) for m in RECT_RE.finditer(s)]


def subtract(r, o) -> list[tuple[int, int, int, int]]:
    """core의 Rect.subtract와 같은 계산(r에서 o와 겹친 부분을 뺀 조각들)."""
    l, t, rr, b = max(r[0], o[0]), max(r[1], o[1]), min(r[2], o[2]), min(r[3], o[3])
    if l >= rr or t >= b:
        return [r]
    parts = [(r[0], r[1], r[2], t), (r[0], b, r[2], r[3]), (r[0], t, l, b), (rr, t, r[2], b)]
    return [p for p in parts if p[2] > p[0] and p[3] > p[1]]


def visible_parts(ads, obstacles):
    parts = list(ads)
    for o in obstacles:
        parts = [p for r in parts for p in subtract(r, o)]
    return sorted(parts, key=lambda p: (p[1], p[0]))


def fmt(r) -> str:
    return f"[{r[0]},{r[1]}-{r[2]},{r[3]}]"


# ---------------------------------------------------------------- 명령

def cmd_status(_):
    require_device()
    model = sh("getprop ro.product.model").strip()
    release = sh("getprop ro.build.version.release").strip()
    sdk = sh("getprop ro.build.version.sdk").strip()
    print(f"기기: {model}, Android {release} (API {sdk}), 화면 {screen_size()}")
    for pkg in (KAKAO, PKG):
        m = re.search(r"versionName=(\S+)", sh(f"dumpsys package {pkg} | grep versionName", check=False))
        print(f"{pkg}: {m.group(1) if m else '설치 안 됨'}")
    for key in (ENABLED, A11Y_ON):
        print(f"{key} = {get_setting(key)}")
    path = backup_path()
    print(f"백업: {path if path.exists() else '없음'}")
    print(f"앞에 있는 앱: {foreground() or '알 수 없음'}")
    print("보이고 터치를 받는 창(dumpsys 순서):")
    for w in windows_dump():
        if w["visible"] and w["touchable"] and w["frame"]:
            print(f"  {fmt(w['frame'])} {w['title']}")
    print(f"PIP 창: {[fmt(r) for r in pip_rects()] or '없음'}")
    print(f"덮개 창: {[fmt(r) for r in cover_windows()] or '없음'}")


def cmd_backup(args):
    require_device()
    path = backup_path()
    if path.exists() and not args.force:
        die(f"이미 백업이 있습니다({path}). 원래 값을 지키기 위해 덮어쓰지 않습니다. 정말 새로 찍으려면 --force.")
    values = {k: get_setting(k) for k in (ENABLED, A11Y_ON)}
    if without_ours(values[ENABLED]) != values[ENABLED]:
        die("이미 이 앱 서비스가 켜진 상태입니다. 원래 값이 아니므로 백업하지 않습니다(restore --remove-only로 빼세요).")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"time": time.strftime("%Y-%m-%d %H:%M:%S"), **values}, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"저장: {path}")
    for k, v in values.items():
        print(f"  {k} = {v}")


def cmd_install(_):
    require_device()
    if not APK.exists():
        die(f"APK가 없습니다: {APK} (먼저 gradlew :app:assembleDebug)")
    print(adb("install", "-r", str(APK), timeout=180).strip())


def cmd_enable(_):
    require_device()
    if not backup_path().exists():
        die("먼저 backup을 실행하세요(원래 접근성 설정을 저장해야 되돌릴 수 있습니다).")
    current = get_setting(ENABLED)
    if without_ours(current) != current:
        print("이미 켜져 있습니다.")
        return
    since = device_now()
    put_setting(ENABLED, ":".join(services(current) + [SERVICE]))
    put_setting(A11Y_ON, "1")
    time.sleep(1.0)
    print("켰습니다. 서비스 로그:")
    for line in our_logs(since)[-3:]:
        print("  " + line)


def cmd_restore(args):
    require_device()
    path = backup_path()
    current = get_setting(ENABLED)
    rest = without_ours(current)
    saved = json.loads(path.read_text(encoding="utf-8")) if path.exists() else None
    if args.remove_only or saved is None:
        if saved is None and not args.remove_only:
            die("백업이 없습니다. 이 앱 서비스만 빼려면 --remove-only.")
        target = {ENABLED: rest, A11Y_ON: "1" if rest != "null" else (saved[A11Y_ON] if saved else "0")}
    else:
        if rest != norm(saved[ENABLED]) and not args.exact:
            die(
                "시험 중에 다른 접근성 설정이 바뀐 것 같습니다.\n"
                f"  백업:              {saved[ENABLED]}\n"
                f"  지금(이 앱 뺀 것): {rest}\n"
                "백업대로 되돌리려면 --exact, 이 앱만 빼려면 --remove-only."
            )
        target = {ENABLED: saved[ENABLED], A11Y_ON: saved[A11Y_ON]}
    for key, value in target.items():
        put_setting(key, value)
        print(f"{key} = {get_setting(key)}")
    if args.uninstall:
        print(adb("uninstall", PKG, check=False).strip())
    if saved is not None:
        path.rename(path.with_name(f"{path.stem}.restored-{time.strftime('%Y%m%d-%H%M%S')}.json"))
    print("되돌렸습니다.")


def set_mode(mode: str):
    follow = "true" if mode == "follow" else "false"
    sh(f"am broadcast -a {DEBUG_ACTION} -p {PKG} --ez follow_scroll {follow}")


def cmd_check(_):
    """[기준 1] 덮개 창 위치가 덮어야 할 조각과 같은지, 그 영역이 덮개 색인지."""
    require_device()
    require_kakao_front()
    msgs = [log_msg(l) for l in our_logs()]
    # 'ad [...] (타이밍)'은 디버그 빌드에서 덮개가 바뀔 때마다 남는다. 없으면 'cover on [...]'(덮은 조각)으로 대신한다.
    ad_msgs = [m for m in msgs if m.startswith("ad [")] or [m for m in msgs if m.startswith("cover on")]
    ads = parse_rects(ad_msgs[-1].split(" (")[0]) if ad_msgs else []
    above_msgs = [m for m in msgs if m.startswith("windows above KakaoTalk:")]
    above = parse_rects(above_msgs[-1].split(":", 1)[1]) if above_msgs else []
    expected = visible_parts(ads, above)
    covers = cover_windows()
    print(f"서비스가 찾은 광고 칸: {[fmt(r) for r in ads] or '없음(로그에 없음)'}")
    print(f"카톡 위에 뜬 창:      {[fmt(r) for r in above] or '없음'}")
    print(f"덮어야 할 조각:       {[fmt(r) for r in expected] or '없음'}")
    print(f"덮개 창(dumpsys):     {[fmt(r) for r in covers] or '없음'}")
    if any(c in above for c in covers):
        print("경고: 내 덮개가 '카톡 위에 뜬 창'으로 잡혔습니다(내 덮개 가려내기 실패 → 깜빡임 가능).")
    if not covers:
        print("→ 덮개가 없습니다. 채팅 탭인지, 서비스가 켜졌는지(status) 확인하세요.")
        return
    ok = sorted(covers, key=lambda p: (p[1], p[0])) == expected
    print(f"덮개 위치: {'덮어야 할 조각과 같음' if ok else '다름(로그가 오래됐거나 좌표가 어긋남)'}")
    w, h, pixels = screencap_raw()
    for r in covers:
        color, share, n = region_colors(w, h, pixels, r)
        name = COVER_COLORS.get(color, "덮개 색 아님")
        print(f"덮개 {fmt(r)}: #{color[0]:02X}{color[1]:02X}{color[2]:02X} {share * 100:.1f}% ({name}, {n}px)")
        ok &= share > 0.99 and color in COVER_COLORS
    if expected != ads:
        print("참고: 위에 뜬 창(상태 표시줄 등)과 겹친 부분은 덮지 않으므로, 투명한 상태 표시줄 밑으로는 광고가 비쳐 보일 수 있다.")
    print("결과:", "통과" if ok else "확인 필요")


def swipe_x(width: int, top: int, bottom: int) -> int:
    for x in (width // 2, 150, width - 150):
        if not blockers(x, top, bottom):
            return x
    die("스와이프할 세로줄마다 다른 창이 걸려 있습니다(PIP·대화 버블 등). 닫고 다시 하세요.", 3)


def gfx_summary() -> list[str]:
    out = sh(f"dumpsys gfxinfo {KAKAO}")
    keys = ("Total frames rendered", "Janky frames", "50th percentile", "90th percentile", "99th percentile")
    seen, lines = set(), []
    for line in out.splitlines():
        s = line.strip()
        k = next((k for k in keys if s.startswith(k)), None)
        if k and k not in seen:
            seen.add(k)
            lines.append(s)
    return lines


def cmd_scroll(args):
    """[기준 2] 목록을 위아래로 밀고, 덮개가 따라간 통계와 카톡 프레임 지연을 본다."""
    require_device()
    require_kakao_front()
    if args.mode:
        set_mode(args.mode)
    w, h = screen_size()
    y_low, y_high = int(h * 0.75), int(h * 0.40)  # 광고 칸(위쪽) 밖에서 시작한다
    x = swipe_x(w, y_high, y_low)
    since = device_now()
    sh(f"dumpsys gfxinfo {KAKAO} reset")
    print(f"스와이프 x={x}, y {y_low}↔{y_high}, {args.count}회 왕복, {args.duration}ms")
    for _ in range(args.count):
        for a, b in ((y_low, y_high), (y_high, y_low)):
            require_kakao_front()
            hit = blockers(x, y_high, y_low)
            if hit:
                die(f"스와이프할 줄에 다른 창이 떴습니다: {hit[0]['title']} {fmt(hit[0]['frame'])}", 3)
            sh(f"input swipe {x} {a} {x} {b} {args.duration}")
            time.sleep(1.2)
    msgs = [log_msg(l) for l in our_logs(since)]
    tracks = [m for m in msgs if m.startswith("track (")]
    print(f"덮개 갱신 로그 {sum(m.startswith('ad [') for m in msgs)}줄, 따라가기 요약 {len(tracks)}줄:")
    for m in tracks:
        print("  " + m)
    print("카톡 프레임(gfxinfo):")
    for l in gfx_summary():
        print("  " + l)


def relaunch_kakao():
    """런처에서 누른 것처럼 카톡을 앞으로 가져온다(있던 화면으로 돌아감)."""
    comp = sh(f"cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {KAKAO}").strip().splitlines()
    if not comp or "/" not in comp[-1]:
        die("카톡 실행 화면을 찾지 못했습니다. 직접 카톡을 여세요.")
    sh(f"am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x10200000 -n {shlex.quote(comp[-1])}")


def cmd_leave(_):
    """[기준 4] 홈으로 나가면 덮개가 걷히고, 카톡으로 돌아오면 다시 덮는지."""
    require_device()
    require_kakao_front()
    if not cover_windows():
        die("지금 덮개가 없습니다. 광고가 보이는 채팅 탭에서 실행하세요.")
    since = device_now()
    stamp = sh("date +%s.%N; input keyevent KEYCODE_HOME").split()
    time.sleep(1.5)
    off = [l for l in our_logs(since, fmt="epoch") if "cover off" in l]
    try:
        t0, t1 = float(stamp[0]), float(off[0].split()[0])
        print(f"홈 키 → 덮개 걷힘: 약 {int((t1 - t0) * 1000)}ms (기기 시계·로그 기준)")
    except (IndexError, ValueError):
        print("홈 키 → 덮개 걷힘 시간: 로그에서 찾지 못함")
    print(f"홈 화면에서 덮개 창: {[fmt(r) for r in cover_windows()] or '없음(정상)'}")
    relaunch_kakao()
    for _ in range(10):
        time.sleep(0.5)
        if foreground() == KAKAO and cover_windows():
            break
    print(f"카톡 복귀 후 덮개 창: {[fmt(r) for r in cover_windows()] or '없음(확인 필요)'}")


def cmd_cpu(_):
    """[기준 5] 최근 CPU 사용(dumpsys cpuinfo)."""
    require_device()
    out = sh("dumpsys cpuinfo")
    for line in out.splitlines()[:3]:
        print(line)
    for line in out.splitlines():
        if PKG in line or KAKAO in line or "system_server" in line:
            print(line.strip())


def main(argv=None):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description="KakaoAntiAD Android 실기기 점검(adb)")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("status").set_defaults(fn=cmd_status)
    b = sub.add_parser("backup")
    b.add_argument("--force", action="store_true")
    b.set_defaults(fn=cmd_backup)
    sub.add_parser("install").set_defaults(fn=cmd_install)
    sub.add_parser("enable").set_defaults(fn=cmd_enable)
    r = sub.add_parser("restore")
    g = r.add_mutually_exclusive_group()
    g.add_argument("--exact", action="store_true", help="백업과 다르게 바뀌었어도 백업대로 되돌린다")
    g.add_argument("--remove-only", action="store_true", help="지금 목록에서 이 앱 서비스만 뺀다")
    r.add_argument("--uninstall", action="store_true")
    r.set_defaults(fn=cmd_restore)
    sub.add_parser("check").set_defaults(fn=cmd_check)
    s = sub.add_parser("scroll")
    s.add_argument("--mode", choices=("follow", "event-only"))
    s.add_argument("--count", type=int, default=3)
    s.add_argument("--duration", type=int, default=150, help="스와이프 시간(ms). 짧을수록 빠른 플링")
    s.set_defaults(fn=cmd_scroll)
    sub.add_parser("leave").set_defaults(fn=cmd_leave)
    sub.add_parser("cpu").set_defaults(fn=cmd_cpu)
    args = p.parse_args(argv)
    args.fn(args)


if __name__ == "__main__":
    main()
