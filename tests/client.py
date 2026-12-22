"""连上开着调试口的真客户端，等到窗口真的有了页面。"""

import time


def attach(pw, port, seconds=60):
    end = time.time() + seconds
    while True:
        try:
            b = pw.chromium.connect_over_cdp(f"http://127.0.0.1:{port}")
            if b.contexts and b.contexts[0].pages:
                return b.contexts[0].pages[0]
            b.close()
        except Exception:
            if time.time() > end:
                raise
        assert time.time() < end, "客户端开着，但一直没有页面"
        time.sleep(0.5)
