# LexLeo

Lector de PDF para Windows y Android, hecho en Rust, con firma electrónica certificada.

- Lectura continua, pestañas, búsqueda y tamaño a gusto, en modo oscuro o claro.
- Marcas sencillas: resaltar, subrayar, tachar, marcos, flechas, trazos y texto.
- Firma con el certificado del Banco Central de Reserva de El Salvador por medio de UKC, con apariencia editable.
- Cambio de nombre del archivo sin cerrarlo.
- Previsualización al dejar el cursor sobre un PDF en el Explorador de Windows.

En Android, además:

- Escáner propio de documentos, con la cámara o con imágenes de la galería, sin internet ni servicios externos.
- Firma por medio de Firma365, la aplicación del Banco Central de Reserva, y comprobación de la firma al volver.

El instalador para Windows más reciente está en [Releases](https://github.com/ultramilcar/lexleo/releases/latest); el de Android es el archivo `LexLeo.apk` de las versiones [android-v…](https://github.com/ultramilcar/lexleo/releases).

El código se divide en `nucleo` (PDF, firmas, marcas y escáner, común a ambas), `src` (Windows) y `android`.

LexLeo no envía documentos ni datos a ningún servidor. Solo consulta GitHub para saber si hay una versión nueva.
La contraseña de la firma se escribe en la ventana de UKC; LexLeo no la recibe.

Los documentos de la carpeta `pruebas` son ficticios.
