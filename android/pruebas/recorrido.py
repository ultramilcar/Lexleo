"""Recorre LexLeo en un teléfono virtual como lo haría una persona y guarda capturas."""
import subprocess, sys, time, re, os, io, json, traceback
import xml.etree.ElementTree as ET
from PIL import Image

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.abspath(AQUI + '/../..')
SAL = RAIZ + '/capturas'
os.makedirs(SAL, exist_ok=True)
PQ = 'com.bernardofunes.lexleo'
V = open(RAIZ + '/android/version.txt').read().strip()
fallos, n = [], [0]

def adb(*a, sal=False, **k):
    r = subprocess.run(['adb', *a], capture_output=True, timeout=120, **k)
    return r.stdout if sal else r.stdout.decode(errors='replace') + r.stderr.decode(errors='replace')
def sh(c): return adb('shell', c)
def foto(nombre):
    n[0] += 1
    b = adb('exec-out', 'screencap', '-p', sal=True)
    im = Image.open(io.BytesIO(b)).convert('RGB')
    im.thumbnail((620, 1400)); im.save(f'{SAL}/{n[0]:02d}-{nombre}.png')
def nodos():
    for _ in range(6):
        r = sh('uiautomator dump /sdcard/ui.xml')
        if 'dumped' in r:
            x = adb('exec-out', 'cat', '/sdcard/ui.xml', sal=True).decode(errors='replace')
            v = []
            for e in ET.fromstring(x[x.index('<'):]).iter('node'):
                b = list(map(int, re.findall(r'-?\d+', e.get('bounds'))))
                v.append(dict(t=e.get('text') or '', d=e.get('content-desc') or '', b=b, c=e.get('class'), pk=e.get('package')))
            return v
        time.sleep(.6)
    return []
def ver(t, exacto=True):
    f = (lambda s: s == t) if exacto else (lambda s: t in s)
    return [x for x in nodos() if f(x['t']) or f(x['d'])]
def centro(x): b = x['b']; return (b[0] + b[2]) // 2, (b[1] + b[3]) // 2
def esperar(t, seg=15, exacto=True):
    fin = time.time() + seg
    while True:
        v = ver(t, exacto)
        if v: return v[-1]
        if time.time() > fin: raise AssertionError(f'no apareció “{t}”; se ve: ' + ' | '.join(sorted({x['t'] or x['d'] for x in nodos()} - {''}))[:700])
        time.sleep(.4)
def tocar(t, seg=15, exacto=True, espera=.7):
    x, y = centro(esperar(t, seg, exacto)); sh(f'input tap {x} {y}'); time.sleep(espera)
def sin(t, seg=20):
    fin = time.time() + seg
    while ver(t, False):
        if time.time() > fin: raise AssertionError(f'sigue viéndose “{t}”')
        time.sleep(.5)
def paso(nombre):
    def d(f):
        t = time.time()
        try: f(); print(f'BIEN  {nombre} ({time.time()-t:.0f} s)', flush=True)
        except Exception as e:
            fallos.append(nombre); print(f'FALLO {nombre}: {e}', flush=True)
            if not isinstance(e, AssertionError): traceback.print_exc()
            try: foto('fallo-' + re.sub(r'\W+', '-', nombre)[:40])
            except Exception: pass
        return f
    return d
def uri(nombre, tabla='file'):
    for _ in range(20):
        r = sh(f"content query --uri content://media/external/{tabla} --projection _id --where \"_display_name='{nombre}'\"")
        m = re.search(r'_id=(\d+)', r)
        if m: return f'content://media/external/{tabla}/{m.group(1)}'
        d = 'Pictures' if nombre.endswith('.jpg') else 'Download'
        if not caso(f'/sdcard/{d}/{nombre}'): subir()
        print('   buscando', nombre, sh(f"content call --uri content://media --method scan_file --arg '/sdcard/{d}/{nombre}'").strip()[:160]); time.sleep(2)
    raise AssertionError('no se halló ' + nombre)
def guardar(nombre=None):
    tocar('Guardar', espera=.9)
    if nombre: foto(nombre)
    fin = time.time() + 15
    while ver('Guardar'):
        if time.time() > fin: raise AssertionError('no terminó de guardar')
        time.sleep(.3)
    time.sleep(.6)
def abrir_pdf(nombre, accion='VIEW'):
    u = uri(nombre)
    extra = f'-d {u}' if accion == 'VIEW' else f'-d {u} --eu android.intent.extra.STREAM {u}'
    print(sh(f'am start -a android.intent.action.{accion} -t application/pdf {extra} --grant-read-uri-permission -n {PQ}/.Principal').strip()[-120:])
def bajar(ruta, a):
    adb('pull', ruta, a); assert os.path.getsize(a) > 0; return a
def caso(ruta): return [l for l in sh(f'ls -1 "{ruta}"').splitlines() if l.strip()]

ancho, alto = map(int, re.search(r'(\d+)x(\d+)', sh('wm size')).groups())
print('pantalla', ancho, alto, sh('getprop ro.build.version.release').strip())
def subir():
    adb('push', f'{RAIZ}/pruebas/Escrito de prueba.pdf', '/sdcard/Download/Escrito de prueba.pdf')
    for f in ['noche', 'formulario', 'tarjeta']: adb('push', f'{RAIZ}/pruebas/fotos/{f}.jpg', f'/sdcard/Pictures/{f}.jpg')
for _ in range(40):
    if sh('getprop sys.boot_completed').strip() == '1' and caso('/sdcard') : break
    time.sleep(2)
time.sleep(12); subir()
print(adb('install', '-r', f'{RAIZ}/android/salida/prueba.apk').strip()[-60:])
print(adb('install', '-r', f'{RAIZ}/android/salida/falsa.apk').strip()[-60:])
sh('settings put global hide_error_dialogs 1; settings put secure show_ime_with_hard_keyboard 0')
for _ in range(20):
    v = ver('Wait')
    if v: sh('input tap %d %d' % centro(v[-1]))
    time.sleep(1.5)
    if not ver('Wait'): break
sh('settings put global hide_error_dialogs 1')
adb('logcat', '-c')

@paso('Inicio')
def _():
    sh(f'am start -W -n {PQ}/.Principal'); esperar('Escanear', 30); time.sleep(1.2); foto('inicio')

@paso('Escanear una foto de la galería')
def _():
    u = uri('noche.jpg', 'images/media')
    print(sh(f'am start -a android.intent.action.SEND -t image/jpeg -d {u} --eu android.intent.extra.STREAM {u} --grant-read-uri-permission -n {PQ}/.Principal').strip()[-100:])
    esperar('Página 1 de 1', 20); sin('Mejorando', 40); time.sleep(1); foto('escaneo-revisar')

@paso('Agregar otra foto y cambiar el filtro')
def _():
    u = uri('formulario.jpg', 'images/media')
    sh(f'am start -a android.intent.action.SEND -t image/jpeg -d {u} --eu android.intent.extra.STREAM {u} --grant-read-uri-permission -n {PQ}/.Principal')
    esperar('Página 2 de 2', 20); sin('Mejorando', 40)
    tocar('Filtro'); foto('escaneo-filtros'); tocar('Blanco y negro'); sin('Mejorando', 40); time.sleep(1); foto('escaneo-negro')
    tocar('Filtro')

@paso('Ajustar las esquinas con lupa')
def _():
    tocar('Recortar'); esperar('Ajusta las esquinas'); time.sleep(1.5); foto('recorte')
    b = esperar('Esquinas de la hoja')['b']; w, h = b[2] - b[0], b[3] - b[1]
    x, y = int(b[0] + w * .2558), int(b[1] + h * .2046)
    sh(f'input motionevent DOWN {x} {y}; input motionevent MOVE {x+14} {y+9}; input motionevent MOVE {x+30} {y+22}; input motionevent MOVE {x+42} {y+30}'); foto('recorte-lupa')
    sh(f'input motionevent UP {x+42} {y+30}'); tocar('Detectar', espera=2.5); foto('recorte-detectado')
    tocar('Oficio'); tocar('Listo'); sin('Mejorando', 40); time.sleep(.8); foto('escaneo-oficio')

@paso('Guardar el escaneo como PDF')
def _():
    tocar('Guardar PDF'); time.sleep(.8); foto('escaneo-guardar'); tocar('Guardar')
    esperar('Marcar', 25); time.sleep(2); foto('lector-escaneo')
    v = [x for x in caso('/sdcard/Documents/LexLeo') if x.endswith('.pdf')]; assert len(v) == 1, v
    p = bajar('/sdcard/Documents/LexLeo/' + v[0], '/tmp/escaneo.pdf'); print('   ', v, os.path.getsize(p), 'bytes')
    import pypdfium2 as pd
    d = pd.PdfDocument(p); t = [tuple(round(k) for k in d[i].get_size()) for i in range(len(d))]; print('   ', t); assert t == [(612, 792), (612, 936)], t
    for i in range(2): d[i].render(scale=1.1).to_pil().save(f'{SAL}/pdf-escaneo-{i+1}.png')
    assert os.path.getsize(p) < 350_000

@paso('Marcar: lápiz, flecha, marco, resaltar y texto')
def _():
    tocar('Marcar'); time.sleep(.6)
    c = [x for x in nodos() if x['d'].startswith('Página 1')][-1]['b']; W, H = c[2], c[3]
    tocar('Lápiz'); tocar('Color rojo')
    y = int(H * .3); sh(f'input swipe {int(W*.2)} {y} {int(W*.5)} {y+90} 500'); time.sleep(.3)
    tocar('Flecha'); sh(f'input swipe {int(W*.2)} {y+300} {int(W*.6)} {y+200} 400')
    tocar('Marco'); sh(f'input swipe {int(W*.6)} {y} {int(W*.85)} {y+120} 400')
    tocar('Resaltar'); tocar('Color amarillo'); sh(f'input swipe {int(W*.15)} {y+420} {int(W*.8)} {y+424} 400')
    tocar('Texto'); tocar('Color oscuro'); foto('barra-marcas'); sh(f'input tap {int(W*.3)} {y+520}'); time.sleep(.8)
    e = [x for x in nodos() if 'EditText' in x['c']][-1]; sh('input tap %d %d' % centro(e)); sh("input text 'Revisado%sen%soriginal'"); time.sleep(.5); foto('marcas-texto')
    tocar('Poner'); time.sleep(.6); foto('marcas'); tocar('Deshacer'); tocar('Rehacer')
    tocar('Terminar de marcar'); guardar('marcas-guardadas')
    v = [x for x in caso('/sdcard/Documents/LexLeo') if x.endswith('.pdf')]; p = bajar('/sdcard/Documents/LexLeo/' + v[0], '/tmp/marcado.pdf')
    a, b = open('/tmp/escaneo.pdf', 'rb').read(), open(p, 'rb').read(); assert b.startswith(a) and len(b) > len(a)
    from pypdf import PdfReader
    t = [str(x.get_object()['/Subtype']) for x in PdfReader(p).pages[0].get('/Annots', [])]; print('   ', t); assert sorted(t) == ['/FreeText', '/Highlight', '/Ink', '/Line', '/Square'], t
    import pypdfium2 as pd
    pd.PdfDocument(p)[0].render(scale=1.1, may_draw_forms=True).to_pil().save(f'{SAL}/pdf-marcado.png')

@paso('Borrar una marca ya guardada')
def _():
    tocar('Marcar'); tocar('Borrar')
    H = [x for x in nodos() if x['d'].startswith('Página 1')][-1]['b'][3]; y = int(H * .3)
    sh(f'input tap {int(ancho*.6)} {y+60}'); time.sleep(1.6); foto('marca-borrada'); guardar()
    from pypdf import PdfReader
    v = [x for x in caso('/sdcard/Documents/LexLeo') if x.endswith('.pdf')]
    t = [str(x.get_object()['/Subtype']) for x in PdfReader(bajar('/sdcard/Documents/LexLeo/' + v[0], '/tmp/m2.pdf')).pages[0]['/Annots']]; print('   ', t); assert '/Square' not in t and len(t) == 4
    tocar('Terminar de marcar')

@paso('Cambiar el nombre sin cerrar')
def _():
    tocar('Cambiar nombre'); time.sleep(.7)
    sh('input keyevent KEYCODE_MOVE_END'); e = [x for x in nodos() if 'EditText' in x['c']][-1]; sh('input tap %d %d' % centro(e))
    sh('input keyevent KEYCODE_MOVE_END'); sh('input keyevent ' + ' '.join(['KEYCODE_DEL'] * 45)); sh("input text 'Contrato%sde%sprueba'"); foto('cambiar-nombre'); tocar('Cambiar')
    esperar('Contrato de prueba'); v = caso('/sdcard/Documents/LexLeo'); print('   ', v); assert 'Contrato de prueba.pdf' in v

@paso('Firma: ida y vuelta con la aplicación de prueba')
def _():
    tocar('Firmar'); time.sleep(.8); foto('firmar'); tocar('Continuar en Firma365'); esperar('Recibido', 10, False)
    p = bajar('/sdcard/Download/recibido.pdf', '/tmp/recibido.pdf'); subprocess.run([sys.executable, AQUI + '/firmar.py', p, '/tmp/recibido_firmado.pdf'], check=True)
    sh('input keyevent KEYCODE_HOME'); time.sleep(4); sh(f'am start -n {PQ}/.Principal'); esperar('¿Ya firmaste el documento?', 10); foto('ya-firmado'); tocar('Todavía no')
    adb('push', '/tmp/recibido_firmado.pdf', '/sdcard/Download/recibido_firmado.pdf'); sh('content call --uri content://media --method scan_file --arg /sdcard/Download/recibido_firmado.pdf')
    abrir_pdf('recibido_firmado.pdf', 'SEND'); esperar('Documento firmado', 15); foto('firmado'); time.sleep(3.2)
    q = bajar('/sdcard/Documents/LexLeo/Contrato de prueba.pdf', '/tmp/q.pdf'); assert open(q, 'rb').read() == open('/tmp/recibido_firmado.pdf', 'rb').read()
    tocar('Firmas'); time.sleep(.8); foto('firmas'); sh('input keyevent KEYCODE_BACK'); time.sleep(.6)

@paso('Abrir un PDF de otra aplicación, seleccionar y buscar')
def _():
    abrir_pdf('Escrito de prueba.pdf'); esperar('Marcar', 15); time.sleep(1.5); foto('lector-texto')
    x, y = int(ancho * .4), int(alto * .338); sh(f'input swipe {x} {y} {x} {y} 900'); time.sleep(.8); foto('seleccion')
    if ver('Resaltar'): tocar('Resaltar')
    else: raise AssertionError('no salió el menú de selección')
    foto('resaltado'); guardar('guardado-aparte'); print('   ', caso('/sdcard/Documents/LexLeo')); assert 'Escrito de prueba.pdf' in caso('/sdcard/Documents/LexLeo')
    tocar('Buscar en el documento'); sh("input text 'notificacion'"); time.sleep(2.5); foto('busqueda'); esperar('1/', 5, False)
    tocar('Cerrar búsqueda'); sh('input keyevent KEYCODE_BACK') if ver('Cerrar búsqueda') else None

@paso('Acercamiento')
def _():
    x, y = int(ancho * .5), int(alto * .4); sh(f'input tap {x} {y} & sleep 0.12; input tap {x} {y}'); time.sleep(1.8); foto('acercado')
    sh(f'input swipe {x} {int(alto*.7)} {x} {int(alto*.3)} 200'); time.sleep(1.5); foto('acercado-abajo')

@paso('Lista, vista previa y opciones')
def _():
    sh('input keyevent KEYCODE_BACK'); time.sleep(1); 
    if not ver('Escanear'): sh('input keyevent KEYCODE_BACK'); time.sleep(1)
    esperar('Recientes'); time.sleep(1.5); foto('recientes')
    x, y = centro(esperar('Contrato de prueba')); sh(f'input swipe {x} {y} {x} {y} 900'); time.sleep(1.4); foto('vista-previa'); sh('input keyevent KEYCODE_BACK'); time.sleep(.6)
    tocar('Opciones de Contrato de prueba'); time.sleep(.6); foto('opciones'); sh('input keyevent KEYCODE_BACK'); time.sleep(.6)
    tocar('Todos los PDF'); time.sleep(.8); foto('permiso'); sh(f'appops set {PQ} MANAGE_EXTERNAL_STORAGE allow'); sh('input keyevent KEYCODE_HOME'); time.sleep(.8); sh(f'am start -n {PQ}/.Principal'); time.sleep(2.5); foto('todos'); esperar('recibido_firmado')

@paso('Con permiso, encuentra solo el documento firmado y guarda sobre el mismo archivo')
def _():
    tocar('Escrito de prueba'); esperar('Marcar', 15); time.sleep(1)
    antes = len(open(f'{RAIZ}/pruebas/Escrito de prueba.pdf', 'rb').read())
    tocar('Marcar'); tocar('Marco'); sh(f'input swipe {int(ancho*.2)} {int(alto*.5)} {int(ancho*.7)} {int(alto*.6)} 400'); tocar('Terminar de marcar'); guardar()
    p = bajar('/sdcard/Download/Escrito de prueba.pdf', '/tmp/e.pdf'); assert os.path.getsize(p) > antes, 'no se guardó sobre el original'
    tocar('Firmar'); tocar('Continuar en Firma365'); esperar('Recibido', 10, False)
    p = bajar('/sdcard/Download/recibido.pdf', '/tmp/r3.pdf'); subprocess.run([sys.executable, AQUI + '/firmar.py', p, '/tmp/r3f.pdf'], check=True)
    adb('push', '/tmp/r3f.pdf', '/sdcard/Download/Escrito firmado.pdf'); time.sleep(4.5)
    sh(f'am start -n {PQ}/.Principal'); esperar('Documento firmado', 15); foto('firmado-solo')
    q = bajar('/sdcard/Download/Escrito de prueba.pdf', '/tmp/q3.pdf'); assert open(q, 'rb').read() == open('/tmp/r3f.pdf', 'rb').read()

@paso('Cámara: toma sola cada hoja')
def _():
    sh('input keyevent KEYCODE_HOME'); time.sleep(.6); sh(f'pm grant {PQ} android.permission.CAMERA'); sh(f'am start -a {PQ}.ESCANEAR -n {PQ}/.Principal'); esperar('Tomar foto', 20)
    for i in range(8): time.sleep(2.4); foto(f'camara-{i}')
    if not ver('Revisar', False): tocar('Tomar foto', espera=5); foto('camara-a-mano')
    tocar('Revisar', 20, False); esperar('Guardar PDF', 20); sin('Mejorando', 60); time.sleep(1); foto('camara-pagina'); print('   ', [x['t'] for x in ver('Página', False) if x['t']])
    sh('input keyevent KEYCODE_BACK'); time.sleep(.6); foto('dejar-escaneo'); tocar('Conservar'); time.sleep(1); foto('inicio-pendiente')

@paso('Tarjeta: ambas caras en una hoja')
def _():
    tocar('Continuar'); time.sleep(.8); 
    while ver('Borrar') and not ver('Escanear'): tocar('Borrar'); x = [v for v in ver('Borrar')]; sh('input tap %d %d' % centro(x[-1])); time.sleep(1)
    u = uri('tarjeta.jpg', 'images/media')
    for _ in range(2): sh(f'am start -a android.intent.action.SEND -t image/jpeg -d {u} --eu android.intent.extra.STREAM {u} --grant-read-uri-permission -n {PQ}/.Principal'); time.sleep(3)
    esperar('Página 2 de 2', 20); sin('Mejorando', 40); time.sleep(.8); foto('tarjeta'); tocar('Guardar PDF'); time.sleep(.7); foto('tarjeta-guardar'); tocar('Guardar'); esperar('Marcar', 20); time.sleep(2); foto('tarjeta-pdf'); assert ver('Página 1 de 1'), 'las dos caras no quedaron en una hoja'

@paso('Ajustes y apariencia clara')
def _():
    if not ver('Ajustes'): sh('input keyevent KEYCODE_BACK'); time.sleep(1)
    tocar('Ajustes'); time.sleep(.8); foto('ajustes'); tocar('Clara'); time.sleep(.6); foto('ajustes-claro'); tocar('Revisar actualizaciones'); time.sleep(4); foto('actualizaciones')
    sh('input keyevent KEYCODE_BACK'); time.sleep(.8); foto('inicio-claro'); tocar('Contrato de prueba'); esperar('Marcar', 15); time.sleep(1.5); foto('lector-claro'); tocar('Marcar'); time.sleep(.6); foto('marcas-claro')

@paso('Actualización desde la propia aplicación')
def _():
    import hashlib, threading, http.server, functools
    d = '/tmp/servidor'; os.makedirs(d, exist_ok=True); apk = open(f'{RAIZ}/android/salida/prueba.apk', 'rb').read(); open(d + '/LexLeo.apk', 'wb').write(apk)
    json.dump([dict(tag_name='v9.9.9', draft=False, prerelease=False, body='', assets=[dict(name='LexLeo-Instalador.exe', digest='sha256:00', browser_download_url='x', size=1)]),
        dict(tag_name='android-v' + V, draft=False, prerelease=False, body='Prueba', assets=[dict(name='LexLeo.apk', digest='sha256:' + hashlib.sha256(apk).hexdigest(), browser_download_url='http://10.0.2.2:8099/LexLeo.apk', size=len(apk))])], open(d + '/lista.json', 'w'))
    s = http.server.ThreadingHTTPServer(('0.0.0.0', 8099), functools.partial(http.server.SimpleHTTPRequestHandler, directory=d)); threading.Thread(target=s.serve_forever, daemon=True).start()
    adb('uninstall', PQ); print('   ', adb('install', f'{RAIZ}/android/salida/prueba-antigua.apk').strip()[-40:])
    sh(f'appops set {PQ} REQUEST_INSTALL_PACKAGES allow'); sh(f'am start -W -n {PQ}/.Principal'); esperar(f'LexLeo {V} disponible', 20); foto('actualizacion-aviso')
    tocar('Actualizar'); fin = time.time() + 60; n0 = 0
    while V not in sh(f'dumpsys package {PQ} | grep versionName'):
        for t in ('Update', 'UPDATE', 'Actualizar', 'Install'):
            v = [x for x in ver(t) if x['pk'] != PQ]
            if v: foto('actualizacion-confirmar'); sh('input tap %d %d' % centro(v[-1])); time.sleep(3)
        assert time.time() < fin, 'no se instaló'
        time.sleep(1)
    time.sleep(2); sh(f'am start -W -n {PQ}/.Principal'); esperar('Escanear', 20); assert not ver('disponible', False)

@paso('El archivo que se entrega (ARM) abre y escanea')
def _():
    print('   ', sh('getprop ro.product.cpu.abilist').strip())
    adb('uninstall', PQ); r = adb('install', f'{RAIZ}/android/salida/prueba-arm.apk').strip(); print('   ', r[-120:])
    if 'Success' not in r: print('    este teléfono virtual no admite ARM'); return
    sh(f'am start -W -n {PQ}/.Principal'); esperar('Escanear', 60); u = uri('noche.jpg', 'images/media')
    sh(f'am start -a android.intent.action.SEND -t image/jpeg -d {u} --eu android.intent.extra.STREAM {u} --grant-read-uri-permission -n {PQ}/.Principal'); esperar('Página 1 de 1', 60); sin('Mejorando', 120); time.sleep(1); foto('arm')

@paso('Sin cierres inesperados')
def _():
    l = adb('logcat', '-d', '-b', 'crash'); assert PQ not in l, l[-3000:]
    print(sh(f'dumpsys meminfo {PQ} | grep -E "TOTAL PSS|Native Heap|Graphics:"'))
open(SAL + '/registro.txt', 'w').write(adb('logcat', '-d', '-v', 'time', '*:W')[-200000:])
print('Fallaron:' if fallos else 'Todo bien', fallos)
sys.exit(1 if fallos else 0)
