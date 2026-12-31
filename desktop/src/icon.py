from PIL import Image,ImageDraw
S=256; im=Image.new('RGBA',(S,S)); d=ImageDraw.Draw(im); d.rounded_rectangle((8,8,248,248),52,fill='#171A1F')
for x,y,c in ((72,150,'#5BC88A'),(128,86,'#C9CED6'),(184,118,'#F2A65A')): d.rounded_rectangle((x-8,48,x+8,208),8,fill='#333A44'); d.rounded_rectangle((x-8,y,x+8,208),8,fill=c); d.ellipse((x-22,y-22,x+22,y+22),fill='#F4F5F7')
im.save('mixer.ico',sizes=[(16,16),(32,32),(48,48),(256,256)])
