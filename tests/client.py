"""连上开着调试口的真客户端，等到窗口真的有了页面。大小固定，结果不随屏幕变。"""

import time


def attach(pw, port, size=(1480, 900), scale=1, seconds=60):
    end = time.time() + seconds
    while True:
        try:
            b = pw.chromium.connect_over_cdp(f"http://127.0.0.1:{port}")
            if b.contexts and b.contexts[0].pages:
                p = b.contexts[0].pages[0]
                view = {"width": size[0], "height": size[1], "deviceScaleFactor": scale, "mobile": False}
                b.contexts[0].new_cdp_session(p).send("Emulation.setDeviceMetricsOverride", view)
                return p
            b.close()
        except Exception:
            if time.time() > end:
                raise
        assert time.time() < end, "客户端开着，但一直没有页面"
        time.sleep(0.5)
