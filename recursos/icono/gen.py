import subprocess
SHEET="M146,26 H262 C286,26 297,38 300,62 C308,128 352,171 418,179 C441,182 454,193 454,217 V398 A88,88 0 0 1 366,486 H146 A88,88 0 0 1 58,398 V114 A88,88 0 0 1 146,26 Z"
LEAF="M328,52 C326,34 340,28 353,40 L441,124 C455,138 447,153 429,150 C374,142 336,106 328,52 Z"
def svg(text2=True,font="Playfair Display",style="italic",w=600,size=78,small=False):
    pdf=('<text x="256" y="318" font-family="Poppins" font-weight="700" font-size="132" text-anchor="middle" fill="#11212D" letter-spacing="1">PDF</text>' if text2 else
         '<text x="256" y="384" font-family="Poppins" font-weight="700" font-size="172" text-anchor="middle" fill="#11212D" letter-spacing="-4">PDF</text>')
    name=f'<text x="256" y="408" font-family="{font}" font-style="{style}" font-weight="{w}" font-size="{size}" text-anchor="middle" fill="#253745">LexLeo</text>' if text2 else ''
    sw=9 if not small else 16
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F6F7F7"/><stop offset="1" stop-color="#DDE1E1"/></linearGradient>
<linearGradient id="h" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#EFEFEF"/><stop offset="1" stop-color="#CCD0CF"/></linearGradient></defs>
<g stroke="#9BA8AB" stroke-width="{sw}" stroke-linejoin="round"><path d="{SHEET}" fill="url(#g)"/><path d="{LEAF}" fill="url(#h)"/></g>{pdf}{name}</svg>'''
if __name__=="__main__":
    V=[("Playfair Display","italic",600,78),("Cormorant Garamond","italic",600,92),("Poppins","normal",500,68),("Playfair Display","normal",500,76)]
    from PIL import Image
    im=Image.new("RGB",(1300,560),"white"); im.paste((0x11,0x21,0x2d),(0,280,1300,560))
    for i,v in enumerate(V):
        open("/tmp/i.svg","w").write(svg(True,*v)); subprocess.run(["rsvg-convert","-w","256","/tmp/i.svg","-o","/tmp/i.png"],check=True)
        p=Image.open("/tmp/i.png"); im.paste(p,(10+i*262,12),p); im.paste(p,(10+i*262,292),p)
    x=1070
    for s,t in((48,True),(32,False),(24,False),(16,False)):
        open("/tmp/i.svg","w").write(svg(t,small=not t)); subprocess.run(["rsvg-convert","-w",str(s),"/tmp/i.svg","-o","/tmp/i.png"],check=True)
        p=Image.open("/tmp/i.png"); im.paste(p,(x,100),p); im.paste(p,(x,380),p); x+=s+14
    im.save("/tmp/iconos.png")
    from PIL import Image
    import io
    ims=[]
    for s in (256,128,64,48,40,32,24,20,16):
        open("/tmp/i.svg","w").write(svg(s>=48,small=s<48)); subprocess.run(["rsvg-convert","-w",str(s),"/tmp/i.svg","-o","/tmp/i.png"],check=True)
        ims.append(Image.open("/tmp/i.png").convert("RGBA").copy())
    ims[0].save("lexleo.ico",sizes=[i.size for i in ims],append_images=ims[1:]); ims[0].save("lexleo-256.png")
    open("lexleo.svg","w").write(svg())
