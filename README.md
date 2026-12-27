# Device Monitor

Monitor de batería para Windows 11 x64, escrito en Rust. Muestra el mouse, los audífonos y el mando en una sola franja. Funciona localmente, sin cuentas, telemetría ni conexión a Internet.

| Dispositivo | Conexión | Nivel de batería |
| --- | --- | --- |
| Logitech PRO X2 SUPERSTRIKE | Receptor LIGHTSPEED | Porcentaje reportado por HID++ cuando está disponible |
| Logitech PRO X Wireless | Receptor USB | Estimación por voltaje durante la descarga |
| HyperX Cloud II Wireless | Receptor USB Kingston o HP | Consulta HID de porcentaje, pendiente de verificación con el receptor físico |
| PlayStation DualSense | USB o Bluetooth | Estimación por tramos y estado de carga |

El símbolo ≈ identifica las estimaciones. Una raya indica que falta una lectura válida. La barra cambia a rojo si queda un 20 % o menos y el dispositivo está descargando.

## Inicio rápido

Se necesita Rust estable para Windows x64 con MSVC y el SDK de Windows. El proyecto no utiliza crates externos. Abre PowerShell en la carpeta que contiene `Cargo.toml` y ejecuta estos comandos.

~~~powershell
cargo test --locked --offline
cargo build --locked --release --offline
.\target\release\device-monitor.exe
~~~

El ejecutable se genera sin firma. El icono está integrado. En la sección [Compilación local](#compilación-local) se describen las pruebas con hardware y escritorio.

## Controles

- Abre **Mostrar dispositivos** desde F10, el botón de ajustes o el menú de clic derecho de la franja o del icono de respaldo. Marca o desmarca cada modelo. Puedes dejar solo los HyperX. Siempre queda al menos uno visible y puedes volver a marcar cualquiera aunque esté desconectado.
- La selección se recuerda por usuario en `%LOCALAPPDATA%\DeviceMonitor\visible-v1.bin`. Guarda un byte al cambiar la selección. Al abrir sin preferencias válidas se muestran los cuatro modelos. La ventana, la franja y el icono de respaldo se adaptan a la selección. A partir de la siguiente ronda la interfaz gráfica omite las consultas a los modelos ocultos. El diagnóstico de consola conserva sus propios filtros.
- Flecha circular o F5 para repetir la lectura. Mientras se consulta, se mantienen visibles los datos de la ronda anterior. Las consultas se ejecutan en segundo plano sin solaparse.
- Botón de ajustes o F10 para elegir 15, 30, 60 o 120 segundos y activar «Siempre visible». El intervalo y «Siempre visible» duran hasta que cierres la aplicación. El valor inicial es 30 segundos.
- Arrastra la barra de título para mover la ventana.

## Franja única en la barra de tareas

La aplicación reúne mouse, audífonos y mando en una sola fila sobre la barra de tareas del segundo monitor de forma predeterminada. Cada símbolo tiene un porcentaje y una barra de nivel. El rayo señala carga y la raya indica que no hay porcentaje. Haz clic en la lista de la ventana principal para alternar los detalles técnicos.

- Minimizar mantiene la franja. Haz clic en ella para abrir la ventana.
- La franja tiene fondo transparente al abrir la aplicación. Para recuperar el fondo oscuro durante la sesión, desmarca «Fondo transparente» con clic derecho sobre los indicadores o desde F10. Los porcentajes y los iconos conservan su color. Las zonas transparentes de los márgenes dejan pasar el clic a la barra de Windows.
- Con clic derecho en la franja o F10 en la ventana, elige «Franja en pantalla principal» o «Franja en segunda pantalla». Hay una sola franja. Si la barra elegida no está disponible o no tiene espacio, se intenta colocar en la otra. Al reiniciar vuelve a preferir la segunda pantalla. La selección afecta solo a la franja, no a la ventana principal de la aplicación.
- El clic derecho permite actualizar, mostrar u ocultar la ventana y salir. La X cierra el programa.
- El programa usa Windows UI Automation para buscar un espacio junto a las notificaciones al iniciar y tras cambios de ventanas, pantalla o barra de tareas. Agrupa avisos cercanos y deja unos dos segundos entre solicitudes durante una ráfaga. No lee nombres ni contenidos de los controles, no captura la pantalla y no modifica el Explorador.
- Una comprobación de respaldo busca huecos cada 30 segundos por si Windows omite un aviso. Si falla el registro de eventos, el respaldo se ejecuta cada tres segundos. En el modo «Colocar encima de la barra» se omite la búsqueda de huecos. La visibilidad y el modo de pantalla completa se comprueban también cada dos segundos con la última posición disponible. El intervalo de batería es independiente.
- Si la barra elegida está ocupada, se intenta usar la otra. Si no hay hueco, la franja se coloca temporalmente encima de la barra. Puedes forzar esta posición con F10 o clic derecho y «Colocar encima de la barra». Cuando ninguna pantalla está disponible, se usa un único icono de respaldo. Pasa el puntero por él para consultar las lecturas. Puede quedar en los iconos ocultos junto al reloj.
- El diagnóstico de texto funciona sin la franja.

## DualSense por USB y Bluetooth

Cuando Windows muestra una conexión USB y otra Bluetooth para DualSense, el monitor consulta únicamente la conexión USB. Si quitas el cable y Bluetooth sigue disponible, la siguiente actualización usará Bluetooth. Pulsa F5 para actualizar al momento.

La app muestra un solo mando. La prioridad se decide por tipo de conexión, sin comparar identificadores personales del mando. Si tienes un mando por USB y otro por Bluetooth, verás el de USB. Si falla la lectura USB, la app muestra el error y vuelve a detectar las conexiones en la siguiente ronda.

Con el mando encendido, actualiza con F5. El monitor pide el modo completo automáticamente si recibe el informe básico de Bluetooth. Si el mando ya envía informes completos, basta con leerlos. El nivel se expresa por tramos. Por ejemplo, el nivel 4 se muestra como ≈45 %.

Algunos juegos que usan DirectInput dejan de reconocer el mando cuando cambia el formato de los informes. En ese caso, abre la ventana del monitor, pulsa F10, desmarca «DualSense · modo completo automático» y apaga y vuelve a encender el mando. Mantén la opción desmarcada durante la partida. Esta preferencia dura hasta que cierres la aplicación. Otros programas también pueden solicitar el modo completo.

Para diagnosticar sin pedir el cambio, añade `--pasivo` en la línea de comandos. Este parámetro solo afecta a la instancia que lo recibe. Si la ventana está abierta, desmarca también la opción de F10.

## Diagnóstico en PowerShell

Los argumentos abren el modo de texto sin ventana gráfica. En PowerShell utiliza la tubería a Out-Host para esperar a que termine el ejecutable gráfico.

~~~powershell
.\device-monitor.exe --once | Out-Host
.\device-monitor.exe --diagnostico --mouse | Out-Host
.\device-monitor.exe --diagnostico --audifonos | Out-Host
.\device-monitor.exe --diagnostico --hyperx | Out-Host
.\device-monitor.exe --diagnostico --dualsense | Out-Host
.\device-monitor.exe --diagnostico --dualsense --pasivo | Out-Host
.\device-monitor.exe --watch=2 | Out-Host
~~~

El monitor espera 30 segundos entre rondas. Cada ronda vuelve a detectar las interfaces y obtiene muestras nuevas. Si un receptor deja de contestar aparece «Sin datos». Esto también puede ocurrir en suspensión. No se guarda un historial. El diagnóstico muestra identificadores de funciones HID++, sin rutas de hardware ni informes de botones.

## HyperX Cloud II Wireless

Conecta el receptor USB, enciende los audífonos, marca «HyperX Cloud II Wireless» y pulsa F5. En la franja el icono naranja corresponde a HyperX y el azul a Logitech. Para comprobar la lectura, compárala con NGENUITY si está disponible. Prueba también al apagar los audífonos y al desconectar el receptor. Si no hay lectura, ejecuta el diagnóstico con `--hyperx` para ver el modelo y las capacidades HID. `--audifonos` sigue seleccionando los Logitech.

La consulta experimental distingue Kingston 0951:1718 (uso FF13:0001) y HP 03F0:0696 o 03F0:018B (uso FF90:0303). Solo envía la consulta de nivel BB 02, comprueba la cabecera y acepta el porcentaje del octavo byte en el rango 0 a 100. Descarta un posible eco vacío de HP. No deduce si está cargando. Un receptor que no responde o una interfaz desconocida deja el nivel sin datos. No se ha verificado la lectura física en estos receptores.

## Interpretación

Si el receptor de los PRO X Wireless devuelve el error HID++ 0x05, la ventana muestra «Batería no disponible» y una raya. Puede ocurrir cuando los audífonos están apagados o en suspensión. El código no identifica por sí solo la causa. Enciende los audífonos y pulsa F5 o espera la próxima actualización. Haz clic en la lista para ver el código técnico. La app solo vuelve a mostrar un porcentaje cuando obtiene una lectura válida.

- Mouse con receptor 046D:C54D, posición 1. Consulta el nombre y busca la función HID++ 1004. Solo presenta un porcentaje directo si el dispositivo declara esa capacidad. También reconoce 1000 y 1001 como alternativas para otros firmwares.
- PRO X Wireless 046D:0ABA. La función 1F20 devuelve voltaje y estado. Durante la descarga se estima el porcentaje con la curva instalada de G HUB para ese modelo. Se promedian los mAh consumidos a igual voltaje, se interpola entre voltajes y se calcula la fracción restante respecto del total de la curva. Puede haber diferencias por carga, consumo, antigüedad o filtrado de G HUB.
- El monitor lee el número de compilación de C:\ProgramData\LGHUB\current.json para localizar depots\<compilación>\pro_headset\pro_x_wireless_headset_battery.xml. Solo lee estos archivos y no los redistribuye. Si el modelo falta, es incompatible o no cubre el voltaje, se identifica la curva alternativa de HeadsetControl para G PRO o se indica que no hay calibración.
- Durante la carga se muestran voltaje y estado. La curva de descarga no sirve para calcular el porcentaje en esa fase. El estado de carga completa procede del dispositivo.
- DualSense 054C:0CE6. Por USB procesa informes 01 de 64 bytes. Ante una entrada Bluetooth básica 01 de 78 bytes, el modo automático lee la característica HID 05 una vez por ronda. Descarta la respuesta de calibración y espera un informe 31 de 78 bytes con CRC válido. Si no llega, deja el nivel sin datos. El mando puede comunicar carga completa por separado.
- Si hay varias interfaces compatibles para un dispositivo, se omite la consulta salvo que sean exactamente dos interfaces de DualSense, una de 64 bytes y otra de 78 bytes. En ese caso se elige la de 64 bytes (USB). El diagnóstico indica la conexión elegida.

## Límites y privacidad

Sin servicios, red, telemetría ni cambios de inicio de Windows. Solo se guarda la selección local de modelos visibles. La consulta HyperX no modifica la configuración del receptor. Se envían consultas HID++ de identificación y batería a las interfaces Logitech seleccionadas. El DualSense se abre en modo de lectura compartida. La solicitud GET_FEATURE puede cambiar el formato de entrada hasta que se apague el mando. No se envían informes de salida ni SET_FEATURE al mando. Hay espera limitada y cancelación de E/S pendiente. La finalización de una cancelación depende del controlador de Windows.

Se probaron las lecturas de ambos Logitech y DualSense USB con procesos de G HUB activos. Con un DualSense físico por Bluetooth se comprobó el paso de informe básico sin batería a informe completo con nivel 4/10 y lecturas pasivas posteriores del mismo nivel. Quedan pendientes las pruebas con Steam y juegos concretos, la precisión durante un ciclo de carga, pruebas prolongadas, el panel compacto, las notificaciones y el inicio opcional.

## Consumo de memoria

El monitor pide a Windows el tamaño necesario para enumerar las interfaces HID. Para la estimación de los audífonos reutiliza un solo búfer al leer los dos archivos de G HUB y conserva únicamente los dos grupos de voltajes que necesita para interpolar. La curva sigue siendo una estimación.

La ventana principal usa una superficie temporal de dibujo a escala 2× hasta el 150 % de escala de Windows y 3× por encima. La franja conserva 3×. Los tamaños del icono de 16 a 64 píxeles están almacenados en formato DIB dentro del ejecutable para evitar cargar el decodificador PNG al abrir la ventana con las escalas habituales.

Para comparar versiones, mantén los mismos dispositivos, monitores, intervalo y estado de la ventana. Con una sola instancia abierta, este comando toma 80 muestras de memoria en unos 41 segundos. La memoria residente incluye páginas compartidas. La memoria privada comprometida puede incluir páginas fuera de la RAM. Las cifras no se suman.

~~~powershell
$app = Get-Process -Name device-monitor
$muestras = foreach ($i in 1..80) {
    Start-Sleep -Milliseconds 500
    $app.Refresh()
    [pscustomobject]@{
        ResidenteMiB = $app.WorkingSet64 / 1MB
        PrivadaMiB = $app.PrivateMemorySize64 / 1MB
    }
}
$muestras | Measure-Object ResidenteMiB,PrivadaMiB -Average -Minimum -Maximum
~~~

## Compilación local

Rust estable x86_64-pc-windows-msvc y herramientas MSVC con el SDK de Windows. Sin crates externos. El archivo build.rs usa rc.exe del SDK de Windows para integrar el icono multirresolución device-monitor.ico y la versión del producto. No es necesario copiar el icono al distribuir el ejecutable.

~~~powershell
cargo fmt --check
cargo test --locked --offline
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --locked --release --offline
.\target\release\device-monitor.exe --once | Out-Host
~~~

La prueba opcional de renderizado consulta los dispositivos reales y crea vista.bmp y detalles.bmp en target. Se ejecuta con `cargo test --locked --offline preview -- --ignored`.

La prueba de la franja y del respaldo requiere una sesión de escritorio con el Explorador de Windows. Ejecuta `cargo test --locked --offline --release -- --ignored --test-threads=1`. Abre y cierra su propia ventana, comprueba el registro y la retirada de los avisos de Windows, simula una ráfaga de cambios de pantalla y verifica el menú y la recuperación del icono sin reiniciar el Explorador ni cambiar la resolución.

## Referencias de protocolos y calibración

- Formatos de consulta de batería documentados en HeadsetControl para [Kingston](https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/hyperx_cloud_2_wireless_kingston.hpp) y [HP](https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/hyperx_cloud_2_wireless.hpp). [Colección HID en Windows y posibles problemas de comunicación con Kingston](https://github.com/Sapd/HeadsetControl/issues/565).
- [Solaar, HID++](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/hidpp20.py)
- [HID++ 1004 y 1F20 en Linux](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-logitech-hidpp.c)
- [HeadsetControl, G PRO](https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/logitech_gpro.hpp)
- [Puntos de calibración de G PRO](https://github.com/Sapd/HeadsetControl/blob/master/lib/devices/protocols/logitech_calibrations.hpp)
- [DualSense, formato y cálculo por tramos](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c)
- [DualSense Explorer, lectura de la característica 05](https://github.com/nondebug/dualsense/blob/main/dualsense-explorer.html)
- [Windows, IOCTL_HID_GET_FEATURE](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/hidclass/ni-hidclass-ioctl_hid_get_feature)
- [SDL, compatibilidad de los informes completos con DirectInput](https://wiki.libsdl.org/SDL3/SDL_HINT_JOYSTICK_ENHANCED_REPORTS)
