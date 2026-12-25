#!/usr/bin/env python3
"""Drive the settings page in a real, headless Firefox. Standard library only.

Usage: tests/ui.py [path/to/mx002] [directory for screenshots]
"""
import base64, json, os, re, shutil, socket, subprocess, sys, tempfile, time

BINARY = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/release/mx002")
SHOTS = sys.argv[2] if len(sys.argv) > 2 else None
START = "# my notes\nbutton.0 = KEY_A  # brush\nbutton.10 = KEY_X\nswap_axes = no\n"
# Called as: pkexec env PREFIX=... /path/to/mx002 --action
PKEXEC = """PATH=/usr/bin:/bin; bin="${2#PREFIX=}/bin"
case "$4" in
    --install) mkdir -p "$bin" && cp "$3" "$bin/mx002" ;;
    *) rm "$bin/mx002" ;;
esac"""


class Firefox:
    def __init__(self, profile):
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        with open(f"{profile}/user.js", "w") as prefs:
            prefs.write(f'user_pref("marionette.port", {port});\n')
            prefs.write('user_pref("intl.accept_languages", "pt-BR, pt, en");\n')
        self.process = subprocess.Popen(
            ["firefox", "--headless", "--marionette", "--no-remote", "--profile", profile],
            env=os.environ | {"MOZ_REMOTE_ALLOW_SYSTEM_ACCESS": "1"},
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(150):
            try:
                self.socket = socket.create_connection(("127.0.0.1", port), 30)
                break
            except OSError:
                time.sleep(0.2)
        self.receive()
        self.id = 0
        self("WebDriver:NewSession", capabilities={"alwaysMatch": {"unhandledPromptBehavior": "accept"}})

    def receive(self):
        size = b""
        while not size.endswith(b":"):
            size += self.socket.recv(1)
        data = b""
        while len(data) < int(size[:-1]):
            data += self.socket.recv(int(size[:-1]) - len(data))
        return json.loads(data)

    def __call__(self, command, **parameters):
        self.id += 1
        message = json.dumps([0, self.id, command, parameters])
        self.socket.sendall(f"{len(message.encode())}:{message}".encode())
        _, _, error, result = self.receive()
        if error:
            raise RuntimeError(f"{command}: {error['message']}")
        return result.get("value", result) if isinstance(result, dict) else result

    def js(self, script, *args):
        return self("WebDriver:ExecuteScript", script=script, args=list(args), sandbox=None)

    def find(self, selector):
        return next(iter(self("WebDriver:FindElement", using="css selector", value=selector).values()))

    def click(self, selector):
        self("WebDriver:ElementClick", id=self.find(selector))

    def type(self, selector, text):
        element = self.find(selector)
        self("WebDriver:ElementClear", id=element)
        self("WebDriver:ElementSendKeys", id=element, text=text)
        self.js("document.activeElement.blur()")

    def keys(self, *actions):
        steps = [{"type": kind, "value": key} for kind, key in actions]
        self("WebDriver:PerformActions", actions=[{"type": "key", "id": "keyboard", "actions": steps}])

    def text(self, selector):
        return self.js("return document.querySelector(arguments[0]).textContent", selector)

    def until(self, script, *args):
        for _ in range(100):
            if self.js(f"return Boolean({script})", *args):
                return
            time.sleep(0.05)
        raise AssertionError(f"never became true: {script} {args}; status: {self.text('#status')}")

    def chrome(self, script, *args):
        self("Marionette:SetContext", value="chrome")
        self.js(script, *args)
        self("Marionette:SetContext", value="content")

    def shot(self, name):
        if SHOTS:
            image = self("WebDriver:TakeScreenshot", full=True)
            with open(f"{SHOTS}/{name}.png", "wb") as out:
                out.write(base64.b64decode(image))


def check(name, actual, expected=True):
    assert actual == expected, f"{name}: {actual!r}, expected {expected!r}"
    print(f"ok  {name}")


CONTRAST = r"""
const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
const rgb = (color, under) => {
  canvas.fillStyle = under ?? '#fff'; canvas.fillRect(0, 0, 1, 1);
  canvas.fillStyle = color; canvas.fillRect(0, 0, 1, 1);
  return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3);
};
const light = (c) => c.map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
  .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
let worst = 99;
for (const node of document.querySelectorAll('p, h1, h2, label, button, summary, legend, input, code, figcaption')) {
  if (!node.offsetParent || node.disabled) continue;
  let parent = node, back = 'transparent';
  while (parent && /^(transparent|rgba\(0, 0, 0, 0\))$/.test(back)) { back = getComputedStyle(parent).backgroundColor; parent = parent.parentElement; }
  const ground = rgb(back), ink = rgb(getComputedStyle(node).color, `rgb(${ground})`);
  const [a, b] = [light(ink), light(ground)].sort((x, y) => y - x);
  worst = Math.min(worst, (a + 0.05) / (b + 0.05));
}
return worst;
"""


def scenario(browser, url, conf):
    def values(key):
        return browser.js("return values()[arguments[0]]", key)

    def load():
        browser("WebDriver:Navigate", url=url)
        browser.until("!document.querySelector('#form').hidden && document.querySelector('#screens button')")

    def save(expected):
        browser.click("#save")
        browser.until("document.querySelector('#status').textContent.includes(arguments[0])", expected)

    load()
    check("shows the file", [values("button.0"), values("button.1"), values("swap_axes")], ["KEY_A", "KEY_SPACE", "false"])
    check("nothing is pending at first", browser.js("return pending()"), 0)
    browser.shot("desktop-light")

    def manage(button, expected):
        browser.click(button)
        browser.until("document.querySelector('#driver-status').textContent.includes(arguments[0])", expected)
        browser.until("!document.querySelector('#install').disabled")

    check("the driver is not installed", [browser.text("#install"), browser.js("return document.querySelector('#uninstall').hidden")], ["Instalar", True])
    manage("#install", "Driver instalado")
    check("it can be removed now", [browser.text("#install"), browser.js("return document.querySelector('#uninstall').hidden")], ["Reinstalar", False])
    browser.shot("installed")
    manage("#uninstall", "A configuração foi mantida")
    manage("#install", "Driver instalado")
    browser.click("#purge")
    browser.js("window.confirm = () => true")
    manage("#uninstall", "Driver e configuração removidos")
    manage("#install", "Driver instalado")

    save("Salvo")
    check("saving without changes keeps the file", open(conf).read(), START)

    browser.type('[id="field-button.0"]', "ctrl + z")
    check("friendly names are accepted", values("button.0"), "KEY_LEFTCTRL+KEY_Z")
    browser.click('[id="field-button.1"] + button')
    control, shift = "\ue009", "\ue008"
    browser.keys(("keyDown", control), ("keyDown", shift), ("keyDown", "s"), ("keyUp", "s"), ("keyUp", shift), ("keyUp", control))
    check("a recorded shortcut", values("button.1"), "KEY_LEFTCTRL+KEY_LEFTSHIFT+KEY_S")
    browser.click('[data-check="swap_axes"]')
    browser.click("#screens button:last-child")
    check("a connected screen fills the sizes", [values("desktop"), values("screen")], ["4240x1134", "1680x1050+2560+84"])
    check("the preview follows", browser.js("return document.querySelector('#desktop-map .used').getAttribute('x')"), "2560")
    browser.js("""const range = document.querySelector('[data-slider=pressure_threshold] input[type=range]');
        range.value = 400; range.dispatchEvent(new Event('input', { bubbles: true }));""")
    check("the slider moves the number", values("pressure_threshold"), "400")
    check("changes are counted", browser.text("#status"), "6 mudanças não salvas")
    save("Salvo")
    check("only the changed lines moved", open(conf).read(),
          "# my notes\nbutton.0 = KEY_LEFTCTRL+KEY_Z  # brush\nbutton.10 = KEY_X\nswap_axes = true\n"
          "button.1 = KEY_LEFTCTRL+KEY_LEFTSHIFT+KEY_S\npressure_threshold = 400\n"
          "desktop = 4240x1134\nscreen = 1680x1050+2560+84\n")
    load()
    check("a reload shows what was saved", [values("button.1"), values("screen")], ["KEY_LEFTCTRL+KEY_LEFTSHIFT+KEY_S", "1680x1050+2560+84"])

    before = open(conf).read()
    browser.type('[id="field-button.2"]', "<img src=x onerror=alert(1)>")
    check("a bad key is explained next to its field", '" não é o nome de uma tecla' in browser.text('[id="error-button.2"]'))
    check("typed markup stays text", browser.js("return document.querySelectorAll('img').length"), 0)
    save("Erro: Corrija 1 campo")
    check("focus goes to the bad field", browser.js("return document.activeElement.id"), "field-button.2")
    browser.shot("error")
    browser.type('[id="field-button.2"]', "alt")
    check("the error leaves once fixed", browser.js("return document.querySelectorAll('.error').length"), 0)
    browser.click('[data-check="strip.enabled"]')
    save("Erro: Corrija 1 campo")
    check("nothing invalid was written", open(conf).read(), before)

    browser.click("#discard")
    check("discard goes back", [browser.js("return pending()"), values("strip.enabled")], [0, "false"])
    browser.click("#undo")
    check("undo restores the edits", values("strip.enabled"), "true")
    browser.click("#discard")
    browser.click("#defaults")
    check("defaults fill the form", [values("button.0"), values("screen")], ["KEY_TAB", "4096x4096+0+0"])
    browser.click("#undo")
    check("undo restores the saved values", browser.js("return pending()"), 0)

    with open(conf, "a") as hand:
        hand.write("mystery = 1\n")
    browser.type('[id="field-button.9"]', "KEY_F9")
    save('opção desconhecida: "mystery"')
    check("a server error keeps what was typed", values("button.9"), "KEY_F9")
    with open(conf, "w") as hand:
        hand.write(before)
    browser.type('[id="field-button.9"]', "KEY_E")

    unlabeled = "return [...document.querySelectorAll('input')].filter((i) => !i.labels.length && !i.ariaLabel).length"
    check("every input has a label", browser.js(unlabeled), 0)
    check("no small targets", browser.js("""return [...document.querySelectorAll('button, input:not([type=checkbox]), label:has([type=checkbox]), summary')]
        .filter((n) => n.offsetParent && n.offsetHeight < 44).length"""), 0)
    browser.js("document.querySelectorAll('details').forEach((d) => { d.open = true; })")
    for width in (320, 390, 768, 1280):
        # Windows cannot get as narrow as a phone, so zoom into a wider one.
        zoom = 2 if width < 500 else 1
        browser("WebDriver:SetWindowRect", width=width * zoom, height=900 * zoom)
        browser.chrome("gBrowser.selectedBrowser.browsingContext.fullZoom = arguments[0]", zoom)
        browser.until("innerWidth === arguments[0]", width)
        check(f"no sideways scrolling at {width}px", browser.js(
            "return document.documentElement.scrollWidth <= innerWidth"))
        browser.shot(f"width-{width}")
    for dark in (0, 1):
        browser.chrome("Services.prefs.setIntPref('layout.css.prefers-color-scheme.content-override', arguments[0])", 1 - dark)
        browser.until(f"matchMedia('(prefers-color-scheme: dark)').matches === {str(bool(dark)).lower()}")
        ratio = browser.js(CONTRAST)
        check(f"text contrast is {ratio:.1f}:1 in the {'dark' if dark else 'light'} theme", ratio >= 4.5)
    browser.shot("desktop-dark")
    background = "return getComputedStyle(document.body).backgroundColor"
    dark = browser.js(background)
    browser.click("#themes [value=light]")
    light = browser.js(background)
    check("the light theme wins over a dark system", light != dark)
    browser.chrome("Services.prefs.setIntPref('layout.css.prefers-color-scheme.content-override', 1)")
    browser.until("matchMedia('(prefers-color-scheme: light)').matches")
    browser.click("#themes [value=dark]")
    check("the dark theme wins over a light system", browser.js(background), dark)
    load()
    check("a reload keeps the theme", [browser.js(background), browser.js("return document.querySelector('#themes [value=dark]').ariaPressed")], [dark, "true"])
    browser.shot("theme-dark")
    browser.click('#themes [value=""]')
    check("automatic follows the system", [browser.js(background), browser.js("return document.cookie")], [light, ""])
    check("Portuguese is the language of this browser", browser.text("h1"), "Configurações do tablet MX002")
    browser.click("#language")
    browser.until("document.documentElement.lang === 'en' && !document.querySelector('#form').hidden && document.querySelector('#screens button')")
    check("the page changes to English", [browser.text("h1"), browser.text("#save"), browser.text("#language")], ["MX002 tablet settings", "Save", "Português"])
    browser.shot("english")
    browser.type('[id="field-button.2"]', "nope")
    save("Error: Fix 1 field")
    browser.type('[id="field-button.2"]', "KEY_F2")
    save("Saved. ")
    browser.type('[id="field-button.2"]', "alt")
    save("Saved. ")
    manage("#uninstall", "The configuration was kept")
    manage("#install", "Driver installed")
    check("nothing is left in Portuguese", browser.js("return [...untranslated]"), [])
    browser.js("document.querySelectorAll('details').forEach((d) => { d.open = true; })")
    letters = """return [document.body.innerText, ...[...document.querySelectorAll('[aria-label]')].map((n) => n.ariaLabel)]
        .join(' ').replace('Português', '').match(/[^ ]*[ãõçáéíóúâêô][^ ]*/gi)"""
    check("no Portuguese accents remain", browser.js(letters), None)
    browser.chrome("gBrowser.selectedBrowser.browsingContext.fullZoom = 2")
    browser("WebDriver:SetWindowRect", width=640, height=1800)
    browser.until("innerWidth === 320")
    check("English fits at 320px", browser.js("return document.documentElement.scrollWidth <= innerWidth"))
    browser.chrome("gBrowser.selectedBrowser.browsingContext.fullZoom = 1")
    browser("WebDriver:SetWindowRect", width=1280, height=900)
    browser.click("#language")
    browser.until("document.documentElement.lang === 'pt-BR' && !document.querySelector('#form').hidden")
    square = """document.documentElement.style.setProperty('--radius', '0px');
        return [...document.querySelectorAll('*')].filter((n) => !/^(0px ?)+$/.test(getComputedStyle(n).borderRadius)).length"""
    check("a radius of 0 squares every element", browser.js(square), 0)


def main():
    work = tempfile.mkdtemp(prefix="mx002-ui-")
    os.makedirs(f"{work}/bin"), os.makedirs(f"{work}/profile"), os.makedirs(f"{work}/config")
    screens = "HDMI-0 connected primary 2560x1080+0+0\\nDP-2 connected 1680x1050+2560+84\\n"
    for name, script in (("xrandr", f"printf '{screens}'"), ("systemctl", "exit 1"),
                         ("pkexec", PKEXEC)):
        with open(f"{work}/bin/{name}", "w") as tool:
            tool.write(f"#!/bin/sh\n{script}\n")
        os.chmod(f"{work}/bin/{name}", 0o755)
    conf = f"{work}/config/mx002.conf"
    with open(conf, "w") as out:
        out.write(START)
    server = subprocess.Popen([BINARY, "--configure"], stdout=subprocess.PIPE, text=True,
                              env={"HOME": work, "XDG_CONFIG_HOME": f"{work}/config", "PATH": f"{work}/bin", "PREFIX": f"{work}/prefix"})
    browser = None
    try:
        url = re.search(r"http\S+", server.stdout.readline())[0]
        browser = Firefox(f"{work}/profile")
        browser("WebDriver:SetWindowRect", width=1280, height=900)
        scenario(browser, url, conf)
        server.kill()
        browser.type('[id="field-button.9"]', "KEY_F8")
        browser.click("#save")
        browser.until("document.querySelector('#status').textContent.includes('perdeu o servidor')")
        print("ok  a closed server is reported\nall passed")
    finally:
        server.kill()
        if browser:
            browser.process.terminate()
            browser.process.wait()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
