"""devcheck.py 시험: 실제 기기 없이 가짜 adb로 판정·안전장치·설정 되돌리기를 확인한다.

android/ 에서: python -m unittest discover -s tools
"""

import contextlib
import io
import json
import shlex
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import devcheck as d  # noqa: E402

W, H = 1080, 2340

KAKAO_WIN = """  Window #9 Window{aa11 u0 com.kakao.talk/com.kakao.talk.activity.main.MainActivity}:
    mOwnerUid=10200 showForAllUsers=false package=com.kakao.talk appop=NONE
    mAttrs={(0,0)(fillxfill) ty=BASE_APPLICATION fmt=TRANSLUCENT
      fl=LAYOUT_IN_SCREEN LAYOUT_INSET_DECOR SPLIT_TOUCH HARDWARE_ACCELERATED}
    mHasSurface=true isReadyForDisplay()=true
    Frames: parent=[0,0][1080,2340] display=[0,0][1080,2340] frame=[0,0][1080,2340] last=[0,0][1080,2340]
    isOnScreen=true
    isVisible=true
"""
COVER_WIN = """  Window #2 Window{5d7c u0 KakaoAntiAD cover}:
    mOwnerUid=10345 showForAllUsers=false package=io.github.bluecube97.kakaoantiad appop=NONE
    mAttrs={(0,420)(1080x234) gr=TOP LEFT CENTER ty=ACCESSIBILITY_OVERLAY fmt=OPAQUE
      fl=NOT_FOCUSABLE LAYOUT_IN_SCREEN LAYOUT_NO_LIMITS HARDWARE_ACCELERATED}
    mFullConfiguration={1.0 mBounds=Rect(0, 0 - 1080, 2340) mAppBounds=Rect(0, 0 - 1080, 2340)}
    mHasSurface=true isReadyForDisplay()=true
    Frames: parent=[0,0][1080,2340] display=[-10000,-10000][10000,10000] frame=[0,420][1080,654] last=[0,420][1080,654]
    isOnScreen=true
    isVisible=true
"""
SYSTEM_WINS = """  Window #0 Window{01 u0 ScreenDecorOverlay}:
    mAttrs={(0,0)(fillxfill) ty=NAVIGATION_BAR_PANEL fmt=TRANSLUCENT
      fl=NOT_FOCUSABLE NOT_TOUCHABLE LAYOUT_IN_SCREEN}
    Frames: parent=[0,0][1080,2340] display=[0,0][1080,2340] frame=[0,0][1080,2340] last=[0,0][1080,2340]
    isVisible=true
  Window #1 Window{02 u0 NavigationBar0}:
    Frames: parent=[0,2214][1080,2340] display=[0,0][1080,2340] frame=[0,2214][1080,2340] last=[0,2214][1080,2340]
    isVisible=true
  Window #3 Window{03 u0 StatusBar}:
    Frames: parent=[0,0][1080,420] display=[0,0][1080,2340] frame=[0,0][1080,420] last=[0,0][1080,420]
    isVisible=true
  Window #4 Window{04 u0 NotificationShade}:
    mHasSurface=false isReadyForDisplay()=false
    Frames: parent=[0,0][1080,2340] display=[0,0][1080,2340] frame=[0,0][1080,2340] last=[0,0][1080,2340]
    isVisible=false
"""
BUBBLE_WIN = """  Window #5 Window{05 u0 Bubbles}:
    package=com.android.systemui
    Frames: parent=[0,0][1080,2340] display=[0,0][1080,2340] frame=[0,1000][170,1170] last=[0,1000][170,1170]
    isVisible=true
"""
CENTER_POPUP = """  Window #6 Window{06 u0 PopupWindow:abc}:
    Frames: parent=[0,0][1080,2340] display=[0,0][1080,2340] frame=[300,1200][800,1500] last=[300,1200][800,1500]
    isVisible=true
"""
PIP_WIN = """  Window #7 Window{07 u0 com.example.video/com.example.video.Player}:
    mFullConfiguration={1.0 winConfig={ mBounds=Rect(-120, 1500 - 360, 1770) mAppBounds=Rect(-120, 1500 - 360, 1770) mWindowingMode=pinned} } mWindowingMode=pinned mBounds=Rect(-120, 1500 - 360, 1770)
    Frames: parent=[-120,1500][360,1770] display=[0,0][1080,2340] frame=[-120,1500][360,1770] last=[-120,1500][360,1770]
    isVisible=true
"""
LOGS = """--------- beginning of main
I/KakaoAntiAD(12345): service connected (freshWindows=true, follow)
I/KakaoAntiAD(12345): windows above KakaoTalk: [[0,0-1080,420], [0,2214-1080,2340]]
I/KakaoAntiAD(12345): cover on [[0,420-1080,654]]
D/KakaoAntiAD(12345): ad [[0,392-1080,654]] (event→applied 14ms, work 3ms)
I/KakaoAntiAD(12345): track (follow): updates=31 span=420ms maxGap=17ms maxJump=48px
"""


def screencap(cover_rows=range(420, 654)):
    pix = bytearray(b"\x20\x20\x20\xff" * (W * H))  # 광고처럼 보이는 다른 색
    for y in cover_rows:
        pix[(y * W) * 4:(y * W + W) * 4] = b"\xff\xff\xff\xff" * W
    return struct.pack("<IIII", W, H, 1, 0) + bytes(pix)


class FakePhone:
    """devcheck가 부르는 adb 명령만 흉내 낸다."""

    def __init__(self):
        self.settings = {d.ENABLED: "com.foo/.Svc$Inner", d.A11Y_ON: "1"}
        self.extra_windows = ""
        self.focus = "com.kakao.talk/com.kakao.talk.activity.main.MainActivity"
        self.raw = screencap()
        self.swipes = []
        self.on_swipe = None
        self.shell_log = []

    def windows(self):
        return "WINDOW MANAGER WINDOWS (dumpsys window windows)\n" + SYSTEM_WINS + COVER_WIN + self.extra_windows + KAKAO_WIN

    def adb(self, *args, binary=False, check=True, timeout=60):
        if args[0] == "devices":
            return "List of devices attached\nR3CW000000\tdevice\n"
        if args[0] == "get-serialno":
            return "R3CW000000\n"
        if args[0] == "exec-out":
            return self.raw
        if args[0] == "logcat":
            return LOGS
        if args[0] in ("install", "uninstall"):
            return "Success\n"
        assert args[0] == "shell", args
        return self.shell(args[1])

    def shell(self, cmd):
        self.shell_log.append(cmd)
        if "mCurrentFocus" in cmd:
            return f"  mCurrentFocus=Window{{aa11 u0 {self.focus}}}\n"
        if cmd.startswith("dumpsys window windows"):
            return self.windows()
        if cmd.startswith("wm size"):
            return f"Physical size: {W}x{H}\n"
        if cmd.startswith("date"):
            return "1732456789\n"
        if cmd.startswith("settings"):
            parts = shlex.split(cmd)
            op, key = parts[1], parts[3]
            if op == "get":
                return self.settings.get(key, "null") + "\n"
            if op == "put":
                self.settings[key] = parts[4]
            if op == "delete":
                self.settings.pop(key, None)
            return ""
        if cmd.startswith("input swipe"):
            self.swipes.append(cmd)
            if self.on_swipe:
                self.on_swipe(self)
            return ""
        return ""


class DevcheckTest(unittest.TestCase):
    def setUp(self):
        self.phone = FakePhone()
        self.tmp = tempfile.TemporaryDirectory()
        patches = [
            mock.patch.object(d, "adb", self.phone.adb),
            mock.patch.object(d, "STATE_DIR", Path(self.tmp.name)),
            mock.patch.object(d.time, "sleep", lambda s: None),
        ]
        for p in patches:
            p.start()
            self.addCleanup(p.stop)
        self.addCleanup(self.tmp.cleanup)
        self.out = io.StringIO()
        redirect = contextlib.redirect_stdout(self.out)
        redirect.__enter__()
        self.addCleanup(redirect.__exit__, None, None, None)

    def run_cmd(self, *argv):
        d.main(list(argv))

    def test_창_목록에서_덮개_PIP_보이는_창을_읽는다(self):
        self.phone.extra_windows = PIP_WIN
        self.assertEqual(d.foreground(), "com.kakao.talk")
        self.assertEqual(d.cover_windows(), [(0, 420, 1080, 654)])
        self.assertEqual(d.pip_rects(), [(-120, 1500, 360, 1770)])  # 화면 밖으로 일부 밀린 PIP
        titles = [w["title"] for w in d.windows_dump() if w["visible"] and w["touchable"]]
        self.assertNotIn("ScreenDecorOverlay", titles)  # 터치를 받지 않는 창
        self.assertNotIn("NotificationShade", titles)  # 접힌 알림창

    def test_스와이프는_다른_창이_걸린_줄을_피한다(self):
        self.phone.extra_windows = BUBBLE_WIN + CENTER_POPUP
        self.assertEqual([w["title"] for w in d.blockers(150, 936, 1755)], ["Bubbles"])
        self.assertEqual([w["title"] for w in d.blockers(540, 936, 1755)], ["PopupWindow:abc"])
        self.assertEqual(d.swipe_x(W, 936, 1755), W - 150)

    def test_스와이프_도중_창이_뜨면_멈춘다(self):
        def popup(phone):
            phone.extra_windows = CENTER_POPUP

        self.phone.on_swipe = popup
        with self.assertRaises(SystemExit) as e:
            self.run_cmd("scroll", "--count", "2")
        self.assertEqual(e.exception.code, 3)
        self.assertEqual(len(self.phone.swipes), 1)

    def test_카톡이_앞에_없으면_입력하지_않는다(self):
        self.phone.focus = "com.android.mms/com.android.mms.ui.ConversationComposer"
        with self.assertRaises(SystemExit):
            self.run_cmd("scroll")
        self.assertEqual(self.phone.swipes, [])

    def test_check는_위_창을_뺀_조각과_덮개_색을_본다(self):
        self.run_cmd("check")
        text = self.out.getvalue()
        self.assertIn("덮어야 할 조각:       ['[0,420-1080,654]']", text)
        self.assertIn("결과: 통과", text)

    def test_check는_덮개_밖으로_광고가_보이면_실패한다(self):
        self.phone.raw = screencap(cover_rows=range(420, 600))
        self.run_cmd("check")
        self.assertIn("결과: 확인 필요", self.out.getvalue())

    def test_설정을_백업하고_켜고_정확히_되돌린다(self):
        self.run_cmd("backup")
        self.run_cmd("enable")
        self.assertEqual(self.phone.settings[d.ENABLED], "com.foo/.Svc$Inner:" + d.SERVICE)
        self.assertTrue(any("'com.foo/.Svc$Inner:" in c for c in self.phone.shell_log))  # $를 셸이 펼치지 않게
        self.run_cmd("restore")
        self.assertEqual(self.phone.settings[d.ENABLED], "com.foo/.Svc$Inner")
        self.assertFalse(d.backup_path().exists())  # 되돌린 백업은 이름을 바꿔 둔다

    def test_원래_값이_없으면_지워서_되돌린다(self):
        self.phone.settings = {}
        self.run_cmd("backup")
        self.run_cmd("enable")
        self.assertEqual(self.phone.settings[d.ENABLED], d.SERVICE)
        self.run_cmd("restore")
        self.assertNotIn(d.ENABLED, self.phone.settings)
        self.assertNotIn(d.A11Y_ON, self.phone.settings)

    def test_백업은_덮어쓰지_않고_켜진_상태도_백업하지_않는다(self):
        self.run_cmd("backup")
        with self.assertRaises(SystemExit):
            self.run_cmd("backup")
        d.backup_path().unlink()
        self.phone.settings[d.ENABLED] += ":" + d.SERVICE
        with self.assertRaises(SystemExit):
            self.run_cmd("backup")

    def test_시험_중_바뀐_설정은_묻지_않고_덮어쓰지_않는다(self):
        self.run_cmd("backup")
        self.run_cmd("enable")
        self.phone.settings[d.ENABLED] += ":com.bar/.Other"  # 사용자가 시험 중에 다른 서비스를 켬
        with self.assertRaises(SystemExit):
            self.run_cmd("restore")
        self.assertIn(d.SERVICE, self.phone.settings[d.ENABLED])
        self.run_cmd("restore", "--remove-only")
        self.assertEqual(self.phone.settings[d.ENABLED], "com.foo/.Svc$Inner:com.bar/.Other")

    def test_백업_파일은_기기별로_저장소_밖에(self):
        self.run_cmd("backup")
        path = d.backup_path()
        self.assertEqual(path.name, "a11y-backup-R3CW000000.json")
        self.assertEqual(json.loads(path.read_text(encoding="utf-8"))[d.ENABLED], "com.foo/.Svc$Inner")


if __name__ == "__main__":
    unittest.main()
