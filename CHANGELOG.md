# Cambios

## 0.2.0

RepoDeck ya no abre solo Claude Code: suma Codex y Antigravity, reglas y verificaciones para los repos, y una forma de revisar todos los cambios juntos.

- Codex y Antigravity, además de Claude Code. Se ven en su propia terminal, con su estado en la fila, y sus conversaciones se pueden retomar.
- Al crear un agente, RepoDeck recomienda cuál usar y dice por qué. Tú confirmas.
- «Seguir con otro agente»: pasa un trabajo a otro desde la barra de un agente que llegó a su límite o desde «Reiniciar». Antes ves y editas el mensaje que va a recibir, y la conversación anterior queda guardada.
- Un agente de Claude Code o Codex que llega a su límite lo dice en su fila, en vez de «Se cortó», y también en el aviso del sistema. En Antigravity todavía no se reconoce.
- En Ajustes, la sección «Agentes» muestra si cada uno está instalado y con sesión, y permite iniciarla.
- Se puede usar RepoDeck con uno solo de los tres agentes.
- En Ajustes puedes ver la versión de Claude Code, Codex y Antigravity, y actualizar cada uno con un botón.
- La barra de desplazamiento ya no tapa el contenido.
- Las reglas de commits rigen también en Codex y Antigravity. En Codex hay un límite si tienes `include_only` en su política de variables.
- Reglas de commits por workspace, con excepciones por repo: firma de los agentes, formato del mensaje, máximo de archivos y ramas protegidas. Se revisan al hacer un commit y al subir en lo que abres desde RepoDeck.
- En Configurar, la sección «Reglas» reemplaza a «Atribución». Lo que ya tenías configurado sigue igual.
- Un cambio de las reglas hecho fuera de Configurar no rige hasta que lo aceptas.
- La fila de un agente avisa los commits que no cumplen, y puedes deshacer los últimos sin subir sin perder sus cambios.
- Con reglas activas se necesita Git 2.54 o más nuevo para abrir agentes, terminales y scripts en ese workspace.
- Verificaciones de cada repo, como sus pruebas: corren cuando un agente termina y cambió el repo, y su fila dice si pasaron. Se configuran en Configurar, en «Verificaciones».
- Los comandos de las verificaciones no corren hasta que los aceptas en tu computador. Aceptados, corren con tus permisos, también sobre el código que escribió el agente.
- Puedes ver la salida de cada verificación y enviarle los fallos al agente.
- Notificaciones del sistema cuando un agente te espera, termina o se corta y RepoDeck está en segundo plano. Se apagan o se eligen en Ajustes.
- Si alguien te espera, «Todos los agentes» abre una bandeja con quienes esperan en todos los workspaces.
- El ícono de «Trabajando» gira, y las esperas que solo tenían texto, como «Trayendo cambios…», lo muestran.
- Enviar desde la conversación ya no borra lo que tengas a medio escribir en la terminal del agente: te avisa y deja tu mensaje en el cuadro.
- En una ventana angosta, los controles del agente ya no se enciman ni quedan cortados.
- En Linux ya no se pierde el último mensaje de un programa que termina enseguida, como el motivo de un error al conectar GitHub.
- Paleta de comandos, con ⌘K en macOS y Ctrl+Shift+K en Linux: llega a un agente, repo o workspace abierto y hace acciones comunes.
- «Cambios», en la barra lateral: los archivos sin commit de todos los repos del workspace, para comentarlos por línea y enviar los comentarios juntos a un agente. Los comentarios sin enviar no se guardan en disco, y se pregunta antes de perderlos.
- El icono de la app aparece junto al nombre, en la franja de arriba, en Inicio y en la bienvenida.
- En macOS, la ventana de instalación muestra qué arrastrar y qué hacer si macOS no abre la app la primera vez.

## 0.1.0

Primera beta de RepoDeck, para macOS y Linux.

- Abre un workspace que ya existe o crea uno desde la plantilla.
- Muestra tus workspaces en tarjetas, con las líneas sin commit de cada uno.
- Muestra la rama, los commits por subir o traer y los cambios locales de cada repo. En la vista de un repo ves qué código cambió, haces pull y retomas conversaciones.
- Abre varios workspaces a la vez, con varios agentes de Claude Code en la raíz o dentro de un repo, y dice cuál te espera.
- Configura lo que Claude recibe en cada workspace (atribución, permisos, instrucciones, skills, subagentes, scripts y SDD) y muestra sus specs.
- Se conecta a tu GitHub con `gh`: clona tus repos o los agrega por url, y publica el workspace si quieres.
- Clona los repos que falten y los actualiza solo en fast-forward.
- Trae seis temas de color y se usa en español o en inglés.
- Avisa cuando hay una versión nueva y se actualiza con un botón.
