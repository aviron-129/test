def head(nav, active, user):
    links = "".join(
        f'<a href="{h}"{" aria-current=\"page\" style=\"text-decoration: underline; text-underline-offset: 6px\"" if n==active else ""}>{n}</a>'
        for n,h in nav)
    return f'''<header class="hd" style="background: #1B1D1F; color: #F3F2EE; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 28px; padding: 8px 24px; min-height: 48px; box-sizing: border-box; font-size: 14px">
<span style="font-weight: 600">[НАЗВАНИЕ ВУЗА]</span>
<nav style="display: flex; flex-wrap: wrap; gap: 6px 20px">{links}</nav>
<div style="margin-left: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 6px 16px; font-size: 14px">
<span style="color: #D8D6CF">RU · <a href="#">UZ</a> · <a href="#">EN</a></span>
<span style="color: #D8D6CF">{user}</span>
<a href="Main.dc.html">Выйти</a>
</div>
</header>'''
ROOT = '<div style="min-height: 100vh; background: #F3F2EE; color: #1B1D1F; font-family: \'IBM Plex Sans\', system-ui, sans-serif; font-size: 14px; line-height: 1.45">'
TNAV = [("Группы и тесты","Teacher.dc.html"),("Результаты","Results.dc.html")]
def script(w,h):
    return f'''<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
  renderVals() {{ return {{}}; }}
}}
</script>
'''
