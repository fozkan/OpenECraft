# Dimensionado eléctrico, cálculos y verificación

Dimensionado de conductores, cortocircuito y coordinación de protecciones, cálculo de cargas, CEM, seguridad funcional y conjuntos de reglas – todo ello parte de la comprobación del proyecto – y el informe de inspección y ensayo de la instalación.

## Dimensionado eléctrico

**Dimensionado eléctrico** (IEC 60204-1): los hilos situados detrás de un dispositivo de
protección – desde su lado de carga, a través de contactos principales y relés de
sobrecarga – deben soportar su corriente asignada (`Current` del artículo, el valor
superior de un rango de ajuste; intensidad admisible según la tabla 6, método B1); los
cables reciben su caída de tensión hasta las cargas aguas
abajo (√3 para tres conductores, cobre a temperatura de servicio), informe
*Dimensionado de cables*; la comprobación notifica los hilos y cables demasiado delgados
(errores) y las caídas de tensión superiores al 5 %. Un cable que alimenta
dispositivos de protección, por ejemplo el de un cuadro secundario, se comprueba con la
corriente máxima posible: sus corrientes asignadas, sin superar lo que deja pasar el
dispositivo anterior, con los dispositivos tripolares supuestos cargados por igual en
sus fases. Una nota de la comprobación indica esa corriente; si la caída de tensión fuera
entonces excesiva, el cable queda *no verificado* (no en proyectos NFPA). La intensidad
admisible se corrige
según la temperatura ambiente, la agrupación de circuitos (IEC 60364-5-52, B.52.17; un
número entre dos de la tabla toma el factor del mayor), el aluminio y el aislamiento de XLPE. De 150 a 300 mm²
rigen los valores de IEC 60364-5-52 (tablas B.52.4 y B.52.5, método B1, tres conductores
cargados, para 30 °C y corregidos del mismo modo); los mensajes y el informe indican esa
fuente. Un cable cuenta con el material conductor que indica él mismo o su artículo (datos
del artículo `Conductor material: Aluminium`) y, si no, con el del proyecto. Una barra de
un juego de barras del montaje del armario soporta la corriente asignada que indica su
artículo (`Rated current: 800 A`), sin corrección: un hilo en sus conductores con la
sección de la barra (`Bar: Cu 30 x 10 mm`: 300 mm²) que no pertenece a ningún cable ni
tiene tipo de hilo es la barra. Un artículo sin estos datos queda *no verificado*. Un
interruptor-seccionador con fusibles equipado con
cuchillas seccionadoras (subgrupo de artículos `Solid link`, el seccionamiento antes y
después de los transformadores de una medida) solo secciona: no protege nada, no tiene
selectividad propia y la corriente lo atraviesa; la carga de un cable es la corriente
asignada del artículo que aporta la función en su extremo (el mando motorizado de un
interruptor automático, no el interruptor). La corriente atraviesa el
primario de los transformadores de corriente, y los instrumentos de medida
y las funciones genéricas por los pares de puntos de conexión que declara
su definición de función (*Corriente pasante*, `1:2 3:4 5:6 N:N'`); un
contador por transformadores no declara ninguno. El lado de red de un
dispositivo es el que mira al
suministro: las designaciones impares (1, 3, 5), las pares (2, 4, 6) de un dispositivo
alimentado por ellas, como un interruptor-seccionador con fusibles montado al revés; `L1` /
`T1` y `1/L1` / `2/T1` valen como 1 y 2. Un dispositivo cuyas designaciones no indican ningún
lado queda *No verificado*. Igualmente un dispositivo
conectado a una fase o a un potencial positivo, dibujado con un símbolo del proyecto y del que ni el símbolo ni una
definición de función indican el tipo: asígnele una definición de función en sus propiedades. Un
conductor que termina en un dispositivo de protección
más pequeño – una derivación de un embarrado a un interruptor automático – queda
protegido contra sobrecargas por ese dispositivo (IEC 60364-4-43, 433.2.2), salvo que
alimente también un contacto o un interruptor al que no
siga ningún relé de sobrecarga.

**Valores asignados definidos para un dispositivo**: *Corriente nominal* y *Potencia
nominal* en las propiedades de un dispositivo tienen prioridad sobre los datos de su
artículo: en el dimensionado eléctrico, el cálculo de cargas, el cálculo de
cortocircuito, el calentamiento, el bus KNX y la simulación. Si solo se define uno de
los dos para un motor, un accionamiento, un calefactor, una válvula, un freno, un
dispositivo de señalización o una fuente de alimentación, el otro lo sigue en proporción
al del artículo. Son los valores de la función principal del dispositivo (el interruptor
automático, no su mando motorizado; el pulsador, no su piloto). La comprobación notifica
un valor que no es un número mayor que 0; los cálculos toman entonces el del artículo.
Si los artículos de un dispositivo no tienen plantillas de función, protege su artículo
principal; la comprobación notifica un dispositivo dibujado como dispositivo de
protección del que ningún artículo lo es con una corriente nominal.

**Un dispositivo de protección o un relé de sobrecarga cuenta con aquello a lo que se puede
ajustar su artículo**, sea lo que sea lo indicado en el dispositivo como *Ajuste de
corriente* o *Corriente nominal*: un fusible y un interruptor automático de característica
B, C, D, K o Z conservan la corriente del artículo, un rango de ajuste limita el valor a sus
extremos, y la comprobación lo dice. Si el artículo no dice si se puede ajustar (sin
característica ni rango), cuenta la mayor de las dos corrientes. Si el artículo solo indica una corriente que puede ser
el extremo superior de un rango (un disparador electrónico, un relé) y se indica menos, el
resultado es *No verificado*: indique el rango de ajuste en el artículo, por ejemplo
`100 - 250 A`. Un relé cuyo rango termina por debajo de la corriente de su motor es una
advertencia. Los resultados que se basan en los valores de ejemplo de un artículo inventado
(`GEN.…`) nombran el artículo.
Una corriente del artículo se lee como `63 A`, `3 x 63 A` o un rango como `10 - 16 A`,
`10...16 A` o `10 to 16 A`; otro texto se notifica.

**La caída de tensión cuenta desde la alimentación hasta la carga**: las caídas de los cables
en serie se suman, a través de bornes, contactos y dispositivos de protección, y se comparan
con el límite. Un mensaje por carga, en su último cable, indica la caída total, la parte de
este cable y los cables anteriores; el informe muestra la suma como *Desde la alimentación
(%)*. De varios caminos a una carga (estrella-triángulo, dos alimentaciones) cuenta el de
mayor caída. Detrás de una fuente de alimentación, un transformador y un variador la suma
empieza de nuevo. Las cargas detrás de dispositivos de protección cuentan en los cables
anteriores con el factor de simultaneidad del cálculo de cargas, como máximo con lo que deja
pasar el dispositivo anterior al cable, y en tres fases como repartidas por igual; cada una al
menos con su propia corriente. Si solo la corriente máxima que pueden tomar las cargas es
excesiva, el cable queda *No verificado*. Un cable sin longitud o sección, o cuyo lado de
alimentación no se conoce, no entra en la suma.

**Las cargas detrás de un cable se suman**, por conductor y supuestas en servicio a la vez, a
través de bornes, otros cables, contactos y contactores; una información las nombra y no se
aplica ningún factor de simultaneidad. Un motor alcanzado dos veces (inversión,
estrella-triángulo) cuenta una vez. Los contactores que se enclavan entre sí no se reconocen:
sus motores se suman. De las tomas de corriente cuenta la mayor, como máximo con lo que deja
el dispositivo de protección anterior junto a las otras cargas. Cada dispositivo alcanzado se juzga:
se cuenta, deja pasar la corriente, se sabe que no consume nada (descargador de
sobretensiones, entrada de PLC, voltímetro) o se nombra como *No verificado*. Una corriente
que solo es un límite superior – lo que soportan los contactos, lo que da una fuente de
alimentación – también se suma. Un dispositivo que solo
indica lo que soportan sus contactos, o una carga sin indicación de su consumo, no hace
fallar ningún cable: el resultado es *No verificado*, igual que donde el dibujo no indica
desde qué lado se alimenta un cable. Lo que una tarjeta de PLC u otro dispositivo alimenta en sus
demás puntos de conexión se suma a su propio consumo; si la tarjeta tiene una segunda alimentación
por otro camino, el cable queda *No verificado*. Una fuente de alimentación, un transformador y un
convertidor cuentan solo con sus valores nominales. La tensión de una carga es la que hay entre sus propios puntos de
conexión, a través de dispositivos de protección y contactos: fase y neutro como la indica el neutro, dos fases,
positivo y negativo, o el secundario de un transformador. Junto con la tensión de sus datos cuenta la más baja; una
carga a más de su tensión nominal queda *No verificado*, igual que una potencia sin ninguna tensión. Los arrancadores
suaves cuentan con la corriente del motor que alimentan.

**Un relé de sobrecarga en los devanados de un motor estrella-triángulo**, entre el contactor
de línea y el motor, conduce la corriente nominal dividida por 1,73 y se compara con ella;
uno antes de los contactores conduce la corriente completa.

**Los proyectos según una norma de EE. UU.** se dimensionan con las tablas de NFPA 79:2024
(conjunto de reglas *NFPA 79* o *UL 508A*, o un proyecto nuevo con las convenciones de
EE. UU.) o de NFPA 70:2026 (conjunto de reglas *NFPA 70 (NEC)*); *Tablas de dimensionado*
en las condiciones de instalación elige otras. Cada resultado nombra su tabla, columna y
factores. Un software leyó estos valores de las normas; ninguna persona los ha comparado
con las normas.
- Los tamaños son AWG y kcmil; un hilo en mm² cuenta como el tamaño inferior más próximo.
  El dimensionado de los hilos escribe AWG y kcmil.
- La intensidad admisible depende de la temperatura nominal del aislamiento (60, 75 o
  90 °C) y de los bornes (NFPA 70, 110.14(C)), de la temperatura ambiente y del número de
  conductores activos. Sin aislamiento indicado cuenta la columna de 60 °C; lo que solo una
  superior permitiría queda *no verificado*.
- Un hilo debe soportar la corriente de su dispositivo de protección; se permite
  el siguiente calibre normalizado por encima de su intensidad admisible (240.4(B)), dentro de los límites de los conductores pequeños
  (240.4(D)). En un circuito de motor el dispositivo puede ser mayor (NFPA 79, tabla
  7.2.10.1.1; NFPA 70, tabla 430.52(C)(1)) si un relé de sobrecarga protege el motor; los
  hilos soportan entonces el 125 % del motor mayor y las demás cargas.
- La corriente del motor viene de las tablas 430.248 y 430.250, según la potencia en hp
  (`10 hp`, o una potencia que sea una fila de la tabla) y la tensión. El relé de sobrecarga
  se ajusta según la placa: la corriente nominal del aparato o, si falta, el `Current` de su
  artículo. Si la placa supera la tabla, cuenta para los hilos; por debajo de 1200 rpm
  (velocidad nominal) el valor mayor cuenta para los hilos y el menor para el dispositivo de
  protección. Un motor del que solo se conoce una corriente, o cuya potencia o tensión no
  están en las tablas (7,5 kW, 400 V), se calcula según su placa y queda *no verificado*; uno
  mayor que las tablas cuenta según su placa. Que NFPA 70, 430.6 valga también con NFPA 79 es
  nuestra lectura. Un proyecto no puede indicar sus excepciones: motores de par elevado, de
  varias velocidades, motores de par, bombas de rotor encapsulado y motores marcados solo en
  amperios.
- Los fusibles indican su
  clase en los datos técnicos `Fuse class` (`J time-delay`, `J fast`); sin la rapidez cuenta el
  límite inferior.
- Una caída de tensión superior al 3 % en un cable, o al 5 % desde la alimentación hasta una carga, es un aviso: el NEC lo recomienda, no lo exige.
- Aún sin cubrir, y *no verificados*: conductores de variadores (430.122), protección de
  transformadores (450.5) y, donde deciden, derivaciones, motores de CC y conductores
  estrella-triángulo.
- Cada hilo se juzga por lo que hay más allá de él: un tronco por todas las cargas, una rama
  por las suyas. Las ramas más finas hacia dispositivos de protección o motores quedan *no
  verificadas*, porque las reglas de las derivaciones no se comprueban. Por debajo de 14 AWG un
  dispositivo de mayor calibre queda *no verificado* salvo que sea un
  interruptor electrónico cuyo artículo lo indique (`Trip type: electronic`) con un
  `Current limit`.
- Un relé de sobrecarga o un guardamotor puede ajustarse al 115 % de la corriente de placa del
  motor (430.32), en algunos motores al 125 %: se compara su `Current` (rango de ajuste) o su
  ajuste de corriente. Su `Trip class` cuenta para motores con 16 y 18 AWG; allí el dispositivo
  de protección indica los tamaños para los que está marcado (`Marked for`).
- Lo que el esquema deja abierto queda *no verificado*, nunca como sin carga: anillos, hilos en
  paralelo, un segundo camino u otra alimentación. El neutro y otros conductores de retorno no
  se comprueban, ni los hilos a la salida de una fuente sin dispositivo de protección.
- Una bobina no cuenta como carga; la corriente de su artículo es la de los contactos.
- Los hilos de un cable cuentan como conductores activos, aunque se indique un número menor; un
  cable nunca está al aire libre.
- Un tamaño necesita su unidad: `14`, `250` o `14 THHN` quedan *no verificados*; `2/0` es AWG,
  `2.5` mm².
- Un motor cuenta con la tensión de su circuito o, si falta, con la de su artículo. Sin corriente
  en la placa su relé de sobrecarga queda *no verificado*; sin relé, el motor.
  De varias corrientes (`28/14 A` para `230/460 V`) cuenta la que está en el lugar de la tensión
  de su circuito; si no está claro, una tensión no se puede leer o una sola corriente vale para
  varias tensiones, queda *no verificado*.
- Detrás de contactos, sensores, instrumentos y dispositivos de función desconocida no se siguen
  las cargas: un hilo que allí no soporta el dispositivo de protección más cercano aguas arriba
  queda *no verificado*. El dimensionado nunca hace un hilo más fino.
- Los motores pueden estar enclavados entre sí, lo que el esquema no dice. La propiedad *Los
  motores que alimenta funcionan a la vez* del dispositivo de protección lo indica; que lo
  hacen, también la del proyecto, para todos. Sin ella, un dispositivo admitido solo si todos
  funcionan a la vez queda *no verificado*. Los motores que ningún contactor separa cuentan
  juntos, un motor tras dos contactores cuenta una vez.
- Se supone el servicio de arranque AC-3. Un interruptor automático indica su disparo en los
  datos técnicos `Trip type` (`inverse time` o `instantaneous`); uno de disparo instantáneo
  solo se admite en un arrancador combinado listado y queda *no verificado*.

## Cálculos eléctricos y verificación

Las comprobaciones del cortocircuito, del dimensionado de hilos y cables, de la protección
de los motores contra sobrecarga y de la seguridad funcional tienen uno de tres resultados:
*OK*, *No conforme* o *No verificado*. *No verificado* nombra el dispositivo y lo que falta
(`-Q3: no verificado, falta el poder de corte`). Es un error en la seguridad funcional y en
el cortocircuito (poder de corte, energía pasante, resistencia de los embarrados, longitud y
sección de los cables) y una advertencia en el dimensionado. El cálculo de cargas, el
balance de las fuentes de alimentación y los valores asignados de los conjuntos aún no lo
tienen: omiten aquello de lo que faltan datos, como un motor sin potencia ni corriente.

Los valores predeterminados en los que se apoya un resultado se indican como supuestos
(mensaje del nivel información): característica C, corriente diferencial asignada de 30 mA,
un poder de cierre deducido del poder de corte, los 10 kA y la R/X predeterminados en el
punto de alimentación, una corriente de defecto mínima deducida de la máxima, conductores de
protección de la misma sección que los de fase, 40 °C y un solo circuito.

Cada hilo cuenta con su propia sección, un conductor de cable con la que indica su fila en
el cable y, si no, con la del cable; una entre dos de las tablas cuenta con la corriente
de la menor, y una superior a 300 mm² con la de 300 mm² y no está verificada donde esta no
basta. Los conductores en paralelo entre los
mismos dos puntos de conexión cuentan juntos si son iguales; si no, no están verificados.
Los cables en serie detrás de un dispositivo de protección se suman, y cada uno debe
soportar la energía pasante en su comienzo; donde el dibujo no indica el orden (en paralelo,
en anillo) no están verificados. Detrás de un relé de sobrecarga cuenta su ajuste; los hilos
delante de él también pueden dimensionarse según el ajuste, pero deben soportar la energía
que deja pasar el dispositivo que tienen delante. Un relé o guardamotor que solo se puede
ajustar a más de 1,2 veces la corriente de sus motores es un error (un límite de OpenECraft,
no de una norma), a partir de 1,05 veces una advertencia. La corriente
de un motor es la de su artículo o la *Corriente nominal* indicada en el dispositivo. El comando `size_wires` sustituye
una sección demasiado pequeña, también una escrita a mano, y no indica los hilos que no
puede dimensionar.

Un subsistema redundante (categoría 3 o 4) nombra los dispositivos de su segundo canal o
indica con *Idéntico* que sus dispositivos están instalados dos veces; un subsistema nuevo
empieza sin categoría, sin DCavg y sin medidas contra fallos de causa común. El equipo de
prueba de la categoría 2 no se comprueba.

**Cálculos eléctricos y verificación** (*Herramientas › Cálculos eléctricos…*):
- *Suministro*: tensión, esquema de conexión a tierra (TN-S, TN-C, TN-C-S, TT, IT),
  corriente de cortocircuito máxima y mínima en el punto de suministro, corriente
  asignada;
- *Cortocircuito y coordinación de protecciones* (IEC 60909-0 para redes radiales,
  IEC 60364-4-41, -4-43): la fuente a partir de las corrientes de cortocircuito en el
  punto de suministro (con su R/X) o de un transformador (potencia asignada, uk, pérdidas
  en carga, factor de corrección KT) y de la red aguas arriba (S''kQ); los cables desde
  el suministro hasta cada dispositivo de protección y hasta el final de su circuito (a
  través de los interruptores-seccionadores con fusibles y el primario de los
  transformadores de corriente y los contadores de energía directos); los
  motores asíncronos conectados a la red añaden ILR / IrM = 5 (o `Locked rotor current`)
  cuando superan el 1 % de la corriente del suministro. Los dispositivos de protección de
  la red con sus bandas tiempo-corriente (IEC 60898-1 B / C / D / K / Z, protección de
  motores clase 10, fusibles gG / aM, disparadores electrónicos LSI con `Long-time delay`,
  `Short-time pickup`, `Short-time delay`; datos técnicos del artículo `Characteristic`,
  `Breaking capacity`, `Making capacity`, `Instantaneous trip`, `Let-through energy`,
  `Pre-arcing energy`), sustituidas por las curvas del fabricante cuando se indican
  (`Trip curve min` / `Trip curve max`: `1.5: 600; 3: 20; 10: 0.01` en múltiplos de In,
  `Let-through energy: 1 kA: 8000; 6 kA: 25000`). Las bandas de los fusibles terminan en
  4 ms, una curva del fabricante en su último tiempo: una corriente de defecto más allá
  desconecta más rápido (`< 0.004` s), la energía de paso se toma en ese tiempo. Se
  comprueba: el poder de corte frente a la corriente de cortocircuito y el poder de
  cierre frente a su valor de cresta (κ a partir de R/X), la desconexión con la
  corriente de defecto mínima al final de cada circuito dentro de los tiempos de la
  tabla 41.1 según U0 (TN 0,8 / 0,4 / 0,2 / 0,1 s, TT 0,3 / 0,2 / 0,07 / 0,04 s,
  circuitos de distribución 5 s / 1 s; TT: se necesita un dispositivo diferencial; IT:
  el segundo defecto, a U o, con neutro distribuido, a U0), la resistencia k²S² de los
  cables, la selectividad con el dispositivo aguas arriba (total / parcial hasta una
  corriente) a partir de la tabla de coordinación del fabricante, fusibles gG con una
  relación de 1,6, la energía de prearco de un fusible aguas arriba o las bandas
  tiempo-corriente; la protección de acompañamiento de la tabla de coordinación cubre un
  poder de corte demasiado bajo. Las tablas de coordinación (límites de selectividad y
  de protección de acompañamiento en kA por número de artículo) se editan en la ventana
  y con `coordination_table`. Informes *Cortocircuito y desconexión*, *Selectividad*
  (con su fundamento);
- *Valores asignados de los embarrados* (IEC 61439-1): cada sistema de embarrado del
  diseño del armario frente a las corrientes de cortocircuito en sus barras (las de los
  equipos alimentados desde ellas, si no las del dispositivo aguas arriba o de la
  alimentación) con su `Rated short-time withstand current: 25 kA 1 s` (`Icw`; por
  encima cuenta la energía que deja pasar el dispositivo aguas arriba) y su `Rated peak
  withstand current: 52.5 kA` (`Ipk`), y las corrientes asignadas de los equipos que
  alimenta con el factor de simultaneidad frente a su `Rated current`;
- *Valores asignados del conjunto (IEC 61439)* (IEC 61439-1, -2): cada conjunto del
  diseño del armario (una alineación o un armario solo) con los valores asignados
  declarados en sus propiedades (corriente asignada InA, factor de simultaneidad
  nominal, Icw con su duración, Ipk, Icc con el mayor dispositivo de protección para
  el que vale, grado de protección, forma de separación): InA frente a las corrientes
  asignadas de sus dispositivos de protección de entrada y frente a la corriente que
  puede entrar (por ellos, si no por los dispositivos de protección aguas arriba o
  desde la alimentación), las salidas con el factor de simultaneidad nominal (si no el
  de la tabla 101 según su número) frente a InA; Icw (por encima cuenta la energía que
  deja pasar el dispositivo de protección en los bornes de entrada o aguas arriba), Ipk
  e Icc frente a las corrientes de cortocircuito en los bornes de entrada y en sus
  embarrados, Icc solo con un dispositivo de protección en los bornes de entrada o
  aguas arriba que no sea mayor que aquel para el que vale. Informe *Valores asignados
  del conjunto (IEC 61439)*, comando `assembly_ratings`;
- *Verificación del calentamiento* (IEC 61439-1, 10.10.4), por envolvente del
  diseño y aparte de su estimación de la refrigeración: cada circuito se carga al 80 %
  de la intensidad asignada de sus dispositivos, de modo que un dispositivo cuyo
  artículo tiene una `Rated current` cuenta con 0,8² = 64 % de su `Power loss` (las
  pérdidas crecen con I²), los demás dispositivos y una *Potencia disipada*
  indicada para un dispositivo cuentan enteros, la
  pérdida adicional de la envolvente entera. Un único compartimento hasta 630 A cuyo
  artículo de envolvente indica su potencia disipada admisible
  (`Permissible power loss: 250 W` o `Power loss at 20 K: 87.2 W`) queda verificado
  cuando las pérdidas no la superan y los dispositivos soportan el aire al
  calentamiento que indica el fabricante (10.10.4.2). Si no, hasta 1600 A, el método de
  IEC/TR 60890 (10.10.4.3): la superficie de refrigeración efectiva Ae a partir de las
  caras de la envolvente y sus factores de superficie (techo 1,4, techo cubierto 0,7,
  laterales libres 0,9, laterales contra una pared o un vecino 0,5, sin suelo), el
  calentamiento del aire a media altura Δt0.5 = d · k · P^x y arriba Δt1.0 = c · Δt0.5
  (x = 0,804 sin y 0,715 con aberturas de ventilación, d según las separaciones
  horizontales, k y c según las curvas del informe por Ae, la entrada de aire y la
  forma de la envolvente; hasta Ae = 1,25 m² Δt0.75 hasta el techo; con más de 1,5 m
  de ancho o más de 11,5 m² en secciones ficticias) y la temperatura del aire (35 °C
  de ambiente, o la temperatura ambiente máxima de la envolvente si es mayor) en el
  borde superior de cada dispositivo frente a la temperatura ambiente máxima de su
  artículo (`Max temperature`, `Operating temperature`) o, sin ella, la temperatura
  del aire máxima de las comprobaciones del diseño para dispositivos sin datos. Por
  encima de 1600 A, con más de tres separaciones o una salida de aire menor que 1,1
  veces la entrada, el calentamiento debe verificarse mediante ensayo.
  Aproximaciones: la intensidad asignada de una envolvente es la mayor intensidad
  asignada de sus dispositivos, los circuitos no se limitan juntos a ella, por debajo
  de media altura se prolonga la recta, las aberturas de ventilación de envolventes
  de hasta 1,25 m² no cuentan (todo del lado de la seguridad), y k y c son puntos
  leídos en las curvas de IEC/TR 60890 (tal como los tabula el Electrical installation
  handbook de ABB), interpolados linealmente. Informe *Verificación del
  calentamiento (IEC 61439-1)*; la comprobación advierte cuando las pérdidas o el aire
  en un dispositivo son demasiado altos, el comando `temperature_rise` da los factores;
- *Cálculo de cargas*: motores, accionamientos, calefactores, fuentes de alimentación y
  transformadores de la red con potencia activa / aparente y corriente (`Power`,
  `Current`, `Power factor`, `Efficiency`; una fuente de alimentación con
  potencia en VA como potencia aparente), la carga de cada dispositivo de
  protección (su fase más cargada, cada fase con el factor de simultaneidad de
  sus propias cargas; una carga entre dos fases cuenta en ambas, con la tensión
  entre fases, también en las corrientes de fase y el desequilibrio), la
  demanda con el factor de simultaneidad asignado de IEC 61439-1 (tabla 101) o un factor
  fijado, corrientes de fase y desequilibrio, y el balance de carga de cada fuente de
  alimentación de 24 V (`Coil power`, `Current consumption`); informes *Cálculo de
  cargas*, *Balance de carga de las fuentes de alimentación*;
- *CEM*: cables de motor de los convertidores de frecuencia apantallados en ambos
  extremos, señales analógicas en cables apantallados, sin conductores de potencia y de
  señal en un mismo cable, protección contra sobretensiones;
- *Seguridad funcional* (ISO 13849-1): funciones de seguridad formadas por subsistemas
  con sus dispositivos, categoría, DCavg, operaciones por año y CCF; PL por el
  procedimiento simplificado (figura 5) a partir de `MTTFd` / `B10d` de los artículos o
  de `PL` / `PFHd` certificados, combinados según la tabla 11 o, cuando cada subsistema
  tiene un PFHd, por su suma, con el SIL correspondiente; un segundo canal de otros
  dispositivos se simetriza (D.2), el DCavg procede del `DC` de los dispositivos cuando el
  subsistema no indica ninguno (anexo E), los dispositivos cuyo T10d queda dentro del
  tiempo de misión de 20 años se nombran para su sustitución; informe *Funciones de
  seguridad*;
- *Conjuntos de reglas*: bibliotecas integradas (IEC 60204-1, IEC 61439-1, NFPA 79, UL 508A, NFPA 70,
  ISO 13849-1, CEM) y conjuntos de reglas de cliente (importación / exportación
  JSON) que endurecen los límites (caída de tensión, tiempos de desconexión, secciones
  mínimas, reserva de carga, desequilibrio de fases, selectividad total, apantallamiento,
  protección contra sobretensiones) y añaden comprobaciones "todo elemento de un ámbito
  (proyecto, páginas, dispositivos, artículos, cables, conexiones, potenciales,
  envolventes) que cumpla estas condiciones debe cumplir esta otra"; informe
  *Verificación de reglas*; todos los resultados forman parte de la comprobación del
  proyecto. Una envolvente ofrece sus medidas, su artículo con los datos técnicos, la
  retícula de sus campos (puestos de contador, fijaciones de contador, puestos de
  reserva y de control, módulos, zona del punto de conexión, espacio para equipos
  adicionales, sistemas de red) y la distribuidora del proyecto, de modo que las reglas
  que una distribuidora añade para los armarios de contadores también son un archivo de
  conjunto de reglas (ejemplo: `examples/rule-sets/grid-operator-meter-cabinets.json`).

## Informe de inspección y ensayo

El **informe de inspección y ensayo** (verificación inicial, IEC 60364-6 / DIN VDE
0100-600) tiene cuatro partes: los datos del informe con la inspección visual, las
fuentes de MBTS, MBTP y de circuitos separados, los circuitos con sus resultados, y el
dictamen con la firma. Se muestra en los informes *Informe de inspección y ensayo*
(los circuitos), *Informe de inspección y ensayo: MBTS, MBTP y separación* e
*Informe de inspección y ensayo: resumen*, se edita en el panel *Herramientas › Informe de inspección y ensayo* del editor (las mismas
secciones que la página web: datos del informe e inspección visual, límites, firma, una
sección por fuente y por circuito, *Exportar Excel*), en *Datos de proyecto › Editar en tabla*
(*Informe de inspección y ensayo*, una fila por circuito, e *Informe de inspección y
ensayo: datos*, una fila por valor del informe y de las fuentes), con el comando
`inspection_report` y en la página web del servidor de proyectos.

**Los circuitos** son los dispositivos de protección alimentados desde la red, en el
orden del esquema, rellenados a partir del esquema:

- circuito (designación de dispositivo), descripción (del dispositivo o, si no, su texto
  de función), fases, los cables detrás del dispositivo con sus tipos, la sección (de los
  cables o, si no, de los hilos);
- dispositivo de protección: característica de disparo y corriente asignada (datos del
  artículo, como para el cálculo de cortocircuito);
- dispositivo diferencial que protege el circuito (el propio o uno aguas arriba) con su
  tipo (`Residual current type` del dispositivo o de su artículo; una `S`, como en `A S`,
  marca uno selectivo) y su corriente diferencial asignada;
- la mayor impedancia de bucle admisible: dos tercios de U0 / Ia (Ia: la corriente que
  desconecta dentro del tiempo de la tabla 41.1; IEC 60364-6, anexo C; también en
  esquemas TT, 411.5.4; IT: el segundo defecto, U / 2 Ia o, con neutro distribuido,
  U0 / 2 Ia, 411.6.4), o, cuando un dispositivo diferencial protege el circuito, U0 / IΔn
  (TN, IT) y 50 V / IΔn (TT: RA × IΔn ≤ UL, 411.5.3; Zs incluye RA).

Lo que el proyecto no aporta se muestra como *falta*, nunca se supone: ni característica
C, ni 30 mA, ni límite alguno basado en ellos, a diferencia de los cálculos, que sí los
suponen.

Los resultados de un circuito, conservados tal como se introducen (`0,35`, `> 500`) y
comprobados frente a sus límites:

| Resultado | Límite |
| --- | --- |
| Continuidad del conductor de protección (Ω) | sin límite en la norma; junto a ella la resistencia calculada a partir de los cables del circuito (longitud, sección, material del conductor a 20 °C), una indicación por encima de 1,5 veces ese valor |
| Tensión de ensayo de aislamiento (V) | al menos 500 V hasta 500 V nominales, 1000 V por encima (tabla 6.1) |
| Aislamiento L–PE (MΩ; los conductores de línea, o todos los conductores activos unidos entre sí, respecto a PE) | al menos 1 MΩ |
| Aislamiento N–PE y L–N (MΩ, cuando se miden por separado) | al menos 1 MΩ |
| Impedancia de bucle Zs (Ω) | la mayor impedancia de bucle indicada arriba |
| Caída de tensión (%) | el límite de los conjuntos de reglas (5 % si no hay ninguno) |
| Corriente de disparo del diferencial (mA) | ½ IΔn … IΔn |
| Tiempo de disparo del diferencial a IΔn (ms) | como máximo 300 ms; tipo S 130 … 500 ms |
| Tiempo de disparo del diferencial a 5 × IΔn (ms) | como máximo 40 ms; tipo S 50 … 150 ms |
| Tensión de contacto UB a IΔn (V) | como máximo 50 V |
| Polaridad | OK / No conforme |
| Secuencia de fases (circuitos trifásicos) | OK / No conforme |
| Prueba de funcionamiento (aparamenta, enclavamientos, mandos) | OK / No conforme |
| Verificado por, fecha, instrumento de ensayo, observación | se registran |

Un circuito está *No aprobado* cuando un valor queda fuera de su límite o un ensayo ha
fallado, *Aprobado* cuando constan la continuidad, el aislamiento (con su tensión de
ensayo), la impedancia de bucle, la polaridad, la prueba de funcionamiento, (en
trifásico) la secuencia de fases y (con diferencial) el tiempo de disparo a IΔn,
*Incompleto* en los casos intermedios y *No verificado* si no hay valores.

**MBTS, MBTP y separación eléctrica** (6.4.3.4): cada fuente de alimentación y cada
transformador del esquema es una fuente, con su tensión de salida (el `Voltage` del
artículo después de la `/`, como en `230 V / 24 V DC`, u `Output voltage`; CC para las
fuentes de alimentación, CA para los transformadores). El inspector elige su medida de
protección – MBTS, MBTP, separación eléctrica o ninguna propia – e introduce el
aislamiento de sus circuitos respecto a otros circuitos y a tierra con la tensión de
ensayo: MBTS y MBTP al menos 250 V y 0,5 MΩ (tabla 6.1), separación eléctrica como la
red. Una fuente MBTS o MBTP por encima de 50 V CA o 120 V CC no se aprueba.

**La corriente de defecto medida en el origen** se comprueba frente a los poderes de
corte de los dispositivos de protección (datos del artículo, `Breaking capacity`;
434.5.1): un dispositivo alimentado directamente desde el origen cuyo poder de corte es
inferior no se aprueba, uno situado más abajo (donde la corriente de defecto es menor) se
marca para comprobar; la protección de acompañamiento por el dispositivo aguas arriba
(tablas de coordinación) lo cubre.

**Los datos del informe**: cliente, lugar de la instalación, instalador, motivo del
ensayo (instalación nueva, extensión, cambio, reparación), inspector, instrumentos de
ensayo (IEC 61557), los valores medidos en el origen (impedancia de bucle externa Ze,
corriente de defecto prevista, resistencia de la toma de tierra RA, conexión
equipotencial principal, la resistencia de suelos y paredes aislantes de los
emplazamientos no conductores: al menos 50 kΩ hasta 500 V, 100 kΩ por encima,
IEC 60364-4-41, C.1) y la fecha de la próxima inspección. En un esquema TT, RA no debe
superar 50 V / la mayor corriente diferencial asignada de la instalación. En un esquema
IT el informe añade la prueba de funcionamiento del controlador de aislamiento y la
corriente de un primer defecto Id, que no debe superar 50 V / RA (411.6.2). **La
inspección visual** (6.4.2)
responde a 16 puntos con OK, No conforme o No aplicable: protección contra los choques
eléctricos, barreras cortafuegos, conductores, dispositivos de protección, dispositivos
de seccionamiento y de mando, influencias externas, identificación de N y PE,
dispositivos de mando unipolares en los conductores de línea, esquemas y avisos de
advertencia, rotulación, conexiones, conductores de protección y de equipotencialidad,
accesibilidad, protección complementaria mediante diferenciales de 30 mA como máximo,
protección contra sobretensiones, medidas contra las perturbaciones electromagnéticas.
Se añaden puntos propios para la instalación (los puntos de la edición frente a la que se
verifica la instalación, la lista de comprobación de un cliente); intervienen en el
dictamen como los demás.

**Los límites** son ajustes del informe: cada uno tiene un valor predeterminado y su
origen, y un proyecto fija otros valores cuando difiere la edición de la norma frente a
la que se verifica (*Límites* en la tarjeta del informe de la página web, las filas
`limit.<name>` de *Informe de inspección y ensayo: datos*, `limit.<name>` en el `header`
de `inspection_report`). Los valores predeterminados se compararon con fuentes
secundarias públicas (documentos de fabricantes y de formación) en noviembre de 2026, no
con el texto de las normas:

| Límite | Predeterminado | Origen |
| --- | --- | --- |
| Resistencia de aislamiento mínima de la red | 1 MΩ | IEC 60364-6, tabla 6.1 (6A en la edición de 2006) |
| Resistencia de aislamiento mínima y tensión de ensayo de MBTS y MBTP | 0,5 MΩ a 250 V | IEC 60364-6, tabla 6.1 |
| Parte de U0 / Ia que puede alcanzar la impedancia de bucle medida | ⅔ | IEC 60364-6, anexo informativo (C.61.3.6.2 de la edición de 2006); BS 7671 usa 0,8 |
| Límite convencional de la tensión de contacto UL | 50 V | IEC 60364-4-41, 411.5.3 (TT), 411.6.2 (IT) |
| Tiempo de disparo del diferencial a IΔn / 5 × IΔn | 300 ms / 40 ms | IEC 61008-1, IEC 61009-1 |
| Diferenciales selectivos a IΔn / 5 × IΔn | 130 – 500 ms / 50 – 150 ms | IEC 61008-1, IEC 61009-1 |
| Tensión máxima de MBTS y MBTP | 50 V CA, 120 V CC | IEC 60364-4-41, 414.1.1 |
| Suelos y paredes aislantes | 50 kΩ hasta 500 V, 100 kΩ por encima | IEC 60364-4-41, C.1 (las guías británicas usan 0,5 MΩ) |
| Conductor de protección: indicación por encima de la resistencia calculada | 1,5 veces | OpenECraft; la norma no fija ningún límite |

**El dictamen** del informe es *No aprobado* cuando falla un circuito, una fuente, un
punto de la inspección visual o un valor del informe, *Aprobado* cuando todos los
circuitos y fuentes están aprobados, todos los puntos respondidos, el inspector indicado,
(TT) RA medida y (IT) el controlador de aislamiento probado. **La firma** registra quién
firmó y cuándo; cualquier cambio posterior de los datos o de un resultado retira la
firma. El informe se exporta como libro de Excel (en la página web con una hoja de
resumen, los circuitos y las fuentes).

**En obra, con una tableta o un teléfono:** la página web del servidor de proyectos
([servidor de proyectos](../project-server.md)) muestra el informe de cada proyecto en
*Informe de inspección y ensayo*: una tarjeta con los datos del informe, la inspección
visual, el dictamen y *Firmar el informe*, una tarjeta por fuente de MBTS, MBTP o de
circuitos separados, y después una tarjeta por circuito con los datos
del esquema y los campos de los resultados (teclado numérico, el límite junto a cada
campo, los valores fuera de los límites marcados al instante; la tensión de ensayo de
aislamiento, quién verifica, la fecha de hoy y el último instrumento se rellenan para un
circuito nuevo). Quien puede guardar revisiones o editar el proyecto los introduce allí y
guarda cada tarjeta por separado, sin abrir el proyecto y sin bloqueo; los valores aún no
guardados permanecen en el navegador (también si se pierde la conexión). Los editores que
tienen el proyecto abierto los adoptan con la siguiente revisión; sus propios guardados
los conservan (los datos y los resultados se fusionan tarjeta por tarjeta, como los
registros de comentarios). *Excel* descarga el informe.
