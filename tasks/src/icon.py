from PIL import Image,ImageDraw
S=256; im=Image.new('RGBA',(S,S)); d=ImageDraw.Draw(im); d.rounded_rectangle((8,8,248,248),52,fill='#14171C')
p=[(36,150),(80,150),(104,78),(140,196),(168,118),(184,150),(220,150)]; d.line(p,fill='#5BC88A',width=18,joint='curve')
for q in p: d.ellipse((q[0]-9,q[1]-9,q[0]+9,q[1]+9),fill='#5BC88A')
im.save('src/tasks.ico',sizes=[(16,16),(32,32),(48,48),(256,256)])
