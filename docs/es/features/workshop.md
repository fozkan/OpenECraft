# Asistentes de cableado y montaje

El diseño del armario como lista de comprobación para el taller, en un ordenador o una tableta.

![El asistente de cableado con la lista de comprobación, el hilo actual con sus datos y el hilo resaltado en 3D](../../images/wiring-assistant.png)

## Asistente de cableado

**Asistente de cableado** (en la línea de EPLAN Smart Wiring): el espacio de trabajo
*Cableado* convierte los hilos tendidos del diseño del armario en una lista de
comprobación cómoda de usar con pantalla táctil para el taller – ordenada por
dispositivo, posición, sección o número de hilo – con el hilo actual resaltado en 3D, su
color, sección, longitud, longitud de pelado y la puntera o el terminal de cada extremo
(dos hilos que comparten una puntera doble, uno tras otro, *engastar junto con el cable
hacia …*), y el progreso en hilos y metros. Los hilos se marcan como cableados o como
problema (con una nota); las marcas se guardan en el proyecto, de modo que la
comprobación señala los hilos modificados en el esquema después de haberse cableado. La
versión web abre el asistente directamente con `…/#wiring` (escritorio: `--wiring`), lo
que convierte una tableta en el taller en un puesto de cableado económico; lista de
comprobación con estado como CSV.

Un hilo también se puede conectar **un extremo tras otro**: los botones con los dos puntos de
conexión marcan un extremo, el segundo deja el hilo cableado; hasta entonces cuenta la mitad
en el progreso. Si el esquema modifica el hilo entretanto, se muestra como modificado, también
tras el segundo extremo. *Bloquear* retiene un hilo por ahora, con el motivo en la nota: un
hilo bloqueado se pasa por alto y rechaza cualquier otro estado hasta que *Desbloquear* lo
devuelve al punto en que estaba. El filtro *Modificado* muestra los hilos modificados desde
que se conectaron y los marcados que ya no están en el proyecto. El comando es `mark_wire` con
el estado `from`, `to`, `locked` o `unlocked`.

## Asistente de montaje

**Asistente de montaje** (en la línea de EPLAN Smart Mounting): el conmutador *Montaje*
del espacio de trabajo *Cableado* enumera los elementos del diseño del armario en el
orden de montaje – recortes, carriles, canaletas y barras, dispositivos, accesorios y
después puerta y paredes – con el elemento actual resaltado en 3D, su posición, tamaño y
artículo, y el progreso. Los elementos se marcan como montados o como problema (con una
nota); la comprobación señala los elementos movidos o a los que se asignó otro artículo
después de haberse montado. Comandos `mounting_list`, `mark_mounted` y `remove_old_mounting_marks`; lista de
comprobación con estado como CSV.

Un hilo o elemento pulsado en la vista 2D o 3D se hace visible en su lista de
comprobación; Ajustes › Apariencia › *Desplazarse hasta el hilo o componente seleccionado*
lo desactiva.

## La vista 3D de los asistentes

La vista se gira hacia cada hilo o elemento que pasa a ser el actual. *Mantener la vista* conserva en su
lugar el ángulo, el zoom y el sitio; solo con otro armario, o cuando no se ve nada del armario, muestra
todo el armario desde el mismo lado. *Ajustar* muestra todo el armario desde el lado habitual. El
equipamiento es opaco, translúcido u oculto: el elemento actual, o los dispositivos en ambos extremos del
hilo actual, permanecen siempre opacos, y mientras nada es el actual, todo es opaco. Un clic elige el
equipamiento translúcido, no el oculto; en el asistente de cableado también un hilo detrás del
equipamiento translúcido. El hilo actual se dibuja en el color de la selección en todo su recorrido, sea
cual sea su propio color. Estos ajustes no forman parte del proyecto.

## Encontrar por un código escaneado

Ambos asistentes tienen un campo para un **código escaneado o escrito**. Haga clic en él una vez. Un lector de
códigos de barras o QR que funciona como un teclado escribe el código y envía Intro o Tab; después el campo
queda listo para el siguiente código, también tras marcar el hilo o el elemento. En el asistente de cableado, un
código es el ID de un hilo en las listas para máquinas de hilos, un número de hilo o, si no, un punto de conexión
(`-K1:A1`), un borne o un dispositivo (`-K1`); en el asistente de montaje, una designación de dispositivo o, si
no, un número de artículo. Una designación se encuentra también sin su estructura. Las mayúsculas y minúsculas
solo cuentan si algo está escrito exactamente como el código. De varios resultados viene primero el primero que
aún requiere trabajo, los del armario mostrado antes que los demás; Intro o el mismo código otra vez pasa al
siguiente. El comando es `find_by_code`.
