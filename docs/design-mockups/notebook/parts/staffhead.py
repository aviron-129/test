def head(nav, active, user):
    links = "".join(
        f'<a href="{h}"{" aria-current=\"page\" style=\"text-decoration: underline; text-underline-offset: 6px\"" if n==active else ""}>{n}</a>'
        for n,h in nav)
    return f'''<header class="hd" style="background: #FFFEFA; color: #2B2A33; border-bottom: 1px solid #E4DCCB; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 28px; padding: 8px 24px; min-height: 48px; box-sizing: border-box; font-size: 14px">
<!--BRAND-->
<nav style="display: flex; flex-wrap: wrap; gap: 6px 20px">{links}</nav>
<div style="margin-left: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 6px 16px; font-size: 14px">
<span style="color: #5F5C68">RU · <a href="#">UZ</a> · <a href="#">EN</a></span>
<span style="color: #5F5C68">{user}</span>
<a href="Main.dc.html">Выйти</a>
</div>
</header>'''
ROOT = '<div style="min-height: 100vh; background-color: #FBF7EE; background-image: linear-gradient(#E9EEF4 1px, transparent 1px), linear-gradient(90deg, #E9EEF4 1px, transparent 1px); background-size: 24px 24px; color: #2B2A33; font-family: \'Source Sans 3\', \'Nunito\', system-ui, sans-serif; font-size: 14px; line-height: 1.45">'
TNAV = [("Группы и тесты","Teacher.dc.html"),("Результаты","Results.dc.html")]
def script(w,h):
    return f'''<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
  renderVals() {{ return {{}}; }}
}}
</script>
'''
