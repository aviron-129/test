# Собирает артборды из parts/. Эмблема: замените parts/brand.html на parts/brand.emblem.html
# и положите файл эмблемы в project/assets/misis-emblem.svg.
import json,re,os
P='parts/'; O='project/'
SC=[('Main','Вход',1000),('Student','Мои тесты',1700),('Attempt','Прохождение теста',1300),('Teacher','Преподаватель: группы и тесты',3400),
    ('TestEdit','Создание теста и вопросов',2900),('Results','Результаты и журнал событий',4600),('Department','Кафедра: преподаватели',2600),('Admin','Администратор: кафедры и пользователи',3600)]
brand=open(P+'brand.html').read().strip()
names=[n for n,_,_ in SC]
for n,title,ph in SC:
    helmet=open(P+('helmet.Results.html' if n=='Results' else 'helmet.base.html')).read()
    body=open(P+n+'.body.html').read().replace('<!--BRAND-->',brand)
    script=open(P+n+'.script.html').read()
    doc=lambda b,sc:f'<!doctype html>\n<html lang="ru">\n<head>\n<meta charset="utf-8">\n<title>{title}</title>\n<script src="./support.js"></script>\n</head>\n<body>\n<x-dc>\n{helmet}{b}</x-dc>\n{sc}</body>\n</html>\n'
    open(O+n+'.dc.html','w').write(doc(body,script))
    pb=body
    for m in names: pb=pb.replace(f'"{m}.dc.html',f'"{m}-phone.dc.html')
    ps=re.sub(r'"\$preview":\{"width":\d+,"height":\d+\}',f'"$preview":{{"width":390,"height":{ph}}}',script)
    for m in names: ps=ps.replace(f"'{m}.dc.html",f"'{m}-phone.dc.html")
    open(O+n+'-phone.dc.html','w').write(doc(pb,ps).replace(f'<title>{title}',f'<title>{title}, телефон'))
c=json.load(open(O+'canvas.json'))
for i,(n,title,ph) in enumerate(SC):
    c['boards'][n+'-phone.dc.html']={"x":i*470,"y":4860,"w":390,"h":ph,"title":f"{i+1}т. {title}, телефон","expand":"fill","is_interactive":True}
    if n+'-phone.dc.html' not in c['order']: c['order'].append(n+'-phone.dc.html')
c['notes']['row4']={"x":0,"y":4560,"text":"Телефон, ширина 390","kind":"title1","maxW":3800}
json.dump(c,open(O+'canvas.json','w'),ensure_ascii=False)
print('ok')
