# Política de privacidad

Qué hacen los programas de OpenECraft, sus servidores públicos y su sitio web con sus proyectos, su cuenta y sus datos personales.

Última modificación: 31 de diciembre de 2026. Esta política abarca el editor (escritorio y web), el gestor de
artículos, la línea de comandos y el servidor MCP, el servidor de artículos y el servidor de proyectos, los servicios
públicos del proyecto y el sitio web [openecraft.org](https://openecraft.org).

En resumen:

- OpenECraft no tiene rastreo, ni análisis de uso, ni publicidad, ni informes automáticos de fallos.
- Sus proyectos permanecen donde los guarda. Solo salen de su equipo mediante una función que usted utiliza: un
  servidor de proyectos, una carpeta compartida, un repositorio git, un servicio de IA, un complemento o una
  exportación que entrega a otros.
- Puede dibujar, comprobar y exportar sin cuenta y sin conexión de red.

## Quién es responsable

OpenECraft es un proyecto de código abierto mantenido por Nils Schlemminger. La dirección postal y la de correo
electrónico figuran en el [aviso legal](https://openecraft.org/#legal) del sitio web; envíe allí sus preguntas y
solicitudes sobre sus datos. El responsable del mantenimiento responde de los servicios públicos indicados más abajo.

De un servidor de artículos o de proyectos que gestione su empresa u otra persona responde quien lo gestiona. El
responsable del mantenimiento de OpenECraft no tiene acceso a él ni recibe nada de él. El aviso propio de quien lo
gestiona está en *Privacidad*, en la página web del servidor.

## Qué permanece en su equipo

| Datos | Dónde | Cuánto tiempo |
| --- | --- | --- |
| Proyectos, exportaciones y bases de datos de artículos que guarda | Los archivos y carpetas que elija | Hasta que los elimine |
| Copia de recuperación del proyecto abierto, base de datos local de artículos, proyectos recientes, ajustes, plantillas | Su carpeta de usuario; en Windows `%APPDATA%\OpenECraft` y `%LOCALAPPDATA%\OpenECraft` | Hasta que se sustituyan o eliminen |
| Historial en una carpeta de proyecto: quién cambió qué y cuándo, con su nombre de inicio de sesión o el nombre que haya definido | La carpeta del proyecto; acompaña a la carpeta cuando la entrega | Hasta que lo elimine |
| Chats con el asistente de IA, como máximo 30 por proyecto | Su carpeta de usuario, sin cifrar por OpenECraft | Hasta que elimine el chat o lo sustituyan otros más recientes |
| Certificados y equipos en los que confía | Su carpeta de usuario | Hasta que se eliminen |
| Tokens de sesión, tokens de acceso y claves de servicios de IA que pide recordar a OpenECraft | El Administrador de credenciales de Windows o el llavero de macOS | Hasta que cierre la sesión, los elimine o el servidor los rechace |

Las contraseñas no se guardan. En Linux y en el navegador, los tokens y las claves solo duran hasta que se cierra el
programa o la página. La línea de comandos escribe un archivo de registro solo si indica uno (`OPENECRAFT_LOG`).

Al desinstalar OpenECraft se eliminan los programas, no sus proyectos ni los datos de su carpeta de usuario: elimine
las carpetas indicadas y las sesiones guardadas para borrarlo todo.

## Qué se envía, a quién y cuándo

Todo servicio con el que se contacta recibe la dirección IP de su conexión. Además:

| Destinatario | Cuándo | Qué |
| --- | --- | --- |
| GitHub (búsqueda de actualizaciones) | Al iniciar el editor de escritorio, salvo que lo desactive, y cuando usted lo pide | La consulta de la última versión y la descarga de una actualización |
| Servidor público de artículos de OpenECraft (predefinido) | Cuando abre el portal de datos, inicia el gestor de artículos o busca artículos con la línea de comandos o un agente de IA | Sus búsquedas y los artículos que abre |
| Servidor de artículos o de proyectos que indique | Cuando se conecta, inicia sesión o trabaja con él | Su inicio de sesión, sus búsquedas, los artículos, proyectos y cambios que guarda |
| EPLAN Data Portal, Autodesk Vault | Cuando los conecta | Su inicio de sesión o token de acceso, sus búsquedas, los archivos que intercambia |
| Proveedor de identidad de su empresa (p. ej. Cloudflare Access, Microsoft Entra ID) | Cuando un servidor pide ese inicio de sesión | Lo que introduce en su página de inicio de sesión en el navegador |
| Servicio de IA que conecte | Cuando envía una solicitud al asistente | Véase [Asistente de IA y agentes de IA](#asistente-de-ia-y-agentes-de-ia) |
| Servidor git de un repositorio | Cuando obtiene, envía o abre una pull request | El proyecto confirmado, con el nombre y el correo electrónico de su configuración de git |
| GitHub (informe de error) | Cuando abre el informe en el navegador y lo envía allí | El informe tal como lo ve; una incidencia es pública |

Estos servicios tienen sus propias políticas de privacidad. Algunos tratan datos fuera de la Unión Europea.

## Servidores de proyectos y de artículos

Un servidor almacena lo que sus usuarios guardan en él, para que un equipo pueda trabajar en común:

- **Cuentas:** nombre de usuario, rol, grupos, el perfil que introdujo un administrador o el usuario (nombre completo, código, teléfono,
  correo electrónico) y, en las cuentas locales, la contraseña como hash Argon2. Con un
  directorio de empresa o Cloudflare Access, el nombre (que puede ser una dirección de correo electrónico) y los
  grupos proceden de allí. Una sesión iniciada termina a los 30 días.
- **Proyectos y artículos:** su contenido y sus archivos, con quién los creó y modificó y cuándo. Un servidor de
  proyectos conserva los últimos 50 guardados de un proyecto (quién, cuándo, qué); un servidor de artículos conserva
  las últimas 20 versiones de un artículo, salvo que quien lo gestiona fije otro límite, los favoritos de un usuario
  y quién propuso un artículo.
- **Sesiones de un servidor de proyectos:** usuario, proyecto, inicio, última actividad, fin y número de guardados.
  Se conservan las últimas 5000 sesiones terminadas.
- **Inicios de sesión fallidos:** el nombre de usuario y la dirección IP, en memoria, olvidados una hora después del
  último intento.

Los demás usuarios que pueden ver un proyecto ven quién lo creó, quién lo modificó por última vez, quién trabaja en él
y qué páginas ha bloqueado. Los administradores ven las cuentas y el historial de sesiones. Los roles y permisos de
quien gestiona el servidor determinan quién puede ver y modificar qué ([control de acceso](access-control.md)).

Al eliminar un proyecto o una cuenta en el servidor, desaparece de allí. No se eliminan las copias en las copias de
seguridad, en el historial de sesiones ni en los equipos de otros usuarios; consulte a quien gestiona el servidor.

## Servicios públicos del proyecto

El responsable del mantenimiento gestiona el sitio web, el [editor web](https://editor.openecraft.org), el
[servidor de artículos](https://parts-server.openecraft.org) y el
[servidor de proyectos](https://project-server.openecraft.org) en un servidor alquilado a un proveedor de alojamiento.

- **Registros de acceso:** dirección IP, hora, dirección solicitada (con las palabras de una búsqueda de artículos),
  resultado, página de procedencia y navegador. Sirven para el funcionamiento y la seguridad de los servicios y se
  eliminan al cabo de unas dos semanas. Los programas de servidor registran además errores y cambios, con el nombre
  del usuario y del artículo o proyecto; estos registros se eliminan por tamaño, primero los más antiguos.
- **Cuentas:** para leer artículos no hace falta ninguna; para trabajar en el servidor público de proyectos, sí. Está
  pensado para probar, no para proyectos confidenciales.
- **Copias de seguridad:** se hacen antes de actualizar los servicios; se conservan las cinco últimas. Los datos que
  elimine permanecen en ellas hasta que otras más recientes las sustituyan.

Las bases jurídicas son el uso que usted solicita (artículo 6, apartado 1, letra b, del RGPD) y el interés legítimo en
gestionar los servicios de forma segura (artículo 6, apartado 1, letra f, del RGPD). Los datos no se venden ni se usan
para publicidad.

## Asistente de IA y agentes de IA

El asistente no hace nada hasta que conecta un servicio: Anthropic, OpenAI, Google Gemini, Mistral, OpenRouter, otro
servicio de su elección, un modelo en su propio equipo (Ollama, LM Studio) o el programa de una suscripción (Claude
Code, Codex, Gemini CLI).

- Una solicitud envía su mensaje, el chat hasta ese momento, lo que adjunta (página, selección, mensajes de la
  comprobación) y lo que el asistente lee del proyecto para responder. Con un modelo en su propio equipo, eso se queda allí.
- Los datos van directamente de su equipo al servicio, con su cuenta y sus condiciones. El responsable del
  mantenimiento de OpenECraft no los recibe.
- La lectura se ejecuta de inmediato; un cambio del proyecto espera su permiso, salvo que lo haya dado antes.
- Un agente de IA que usa el servidor MCP o el punto de acceso MCP del editor transmite lo que lee a su propio
  proveedor. El punto de acceso solo acepta programas de su equipo que tengan su token.

No conecte un servicio de IA a proyectos que no pueda entregarle.

## Carpetas compartidas, git y complementos

- **Carpeta de proyecto en un recurso de red:** los programas de los usuarios se conectan directamente entre sí, de
  forma cifrada. Intercambian los nombres de los usuarios y de sus equipos y los cambios del proyecto; el anfitrión
  aprueba quién se une.
- **Git y carpetas en la nube:** quien puede leer el repositorio o la carpeta puede leer el proyecto y su historial.
- **Complementos:** un complemento externo es un programa de su autor y se ejecuta con los permisos de usted. Puede
  leer sus archivos y usar la red; su autor es responsable de lo que haga con ello.

## Editor web y sitio web

El editor web, el gestor de artículos web y el sitio web no usan cookies. Los programas guardan ajustes, proyectos y
chats en el almacenamiento de su navegador; el sitio web guarda allí el cableado calculado. Al borrar los datos del
sitio en el navegador se eliminan. Las demostraciones del sitio web se ejecutan en su navegador y no envían ningún
proyecto.

## Seguridad

- Los programas rechazan conexiones sin cifrar con otros equipos, salvo que desactive esa protección, y muestran el
  código de un certificado desconocido antes de confiar en él.
- Una actualización se comprueba con las sumas de verificación de su versión.
- OpenECraft no cifra los archivos de proyecto, los chats ni los datos de un servidor. Para proyectos confidenciales,
  use el cifrado de su sistema y los permisos de acceso de sus carpetas.

Comunique una vulnerabilidad como indica la [política de seguridad](https://github.com/nilres/OpenECraft/blob/master/SECURITY.md).

## Sus opciones

- **Actualizaciones:** *Ajustes › Actualizaciones › No buscar actualizaciones*, o la variable de entorno `OPENECRAFT_NO_UPDATE_CHECK`.
- **Servidores:** indique otro servidor de artículos en lugar del predefinido; sin conexión con un servidor de
  proyectos no se envía ningún proyecto a uno.
- **Inicios de sesión:** *Mantener la sesión iniciada* (servidor de proyectos) y *Recordar el token en este equipo*
  (EPLAN Data Portal) están desactivados hasta que los elija. *Recordar el inicio de sesión* (servidor de artículos)
  está activado; desmárquelo para iniciar sesión solo durante la sesión. *Cerrar sesión* y *Eliminar token guardado*
  borran lo guardado.
- **Asistente de IA:** elimine un servicio o su clave en *Ajustes › Asistente de IA* y los chats en *Chats*.

## Sus derechos

Cuando se aplica el RGPD, puede solicitar a quien gestiona un servicio el acceso a sus datos, su rectificación,
supresión, limitación o portabilidad, y oponerse a su tratamiento. Puede retirar un consentimiento en cualquier
momento y presentar una reclamación ante una autoridad de protección de datos. Para los servicios públicos del
proyecto, escriba a la dirección del [aviso legal](https://openecraft.org/#legal).

## Cambios de esta política

Este documento cambia con los programas. Su dirección sigue siendo la misma y sus versiones anteriores están en el
[historial del archivo](https://github.com/nilres/OpenECraft/commits/master/docs/es/privacy.md).
