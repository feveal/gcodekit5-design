# Diseñador

El diseñador tiene dos modos diferenciados de trabajo: "Laser 2D" y "CNC 3D". Se puede entrar en ellos de dos formas, una desde el menú Archivo del Diseñador, haciendo "Nuevo 2D" o "Nuevo 3D". También se puede cambiar de modo mediante la selección de Tipo de Maquina en los iconos del panel izquierdo.

En el modo Láser 2D no existe la coordenada Z por lo que está inhabilitada. Este modo se usa principalmente para grabado y corte por láser. En él se puede crear y editar objetos mediante las herramientas propias e importar diseños vectoriales como DXF y SVG. También se pueden importar Imágenes jpg, png, tiff, etc para el grabado.

        Modo láser                    Modo CNC
  <img src="../../help_images/modes.png" alt="Modos Láser y CNC" width="300">

  <img src="../../help_images/designer.png" alt="Diseñador" width="700">
  
- Dependiendo del modo seleccionado se podrán activar o desactivar algunas funciones, por ejemplo en modo CNC 3D no se pueden importar imágenes raster. O en modo Láser no está habilitada la coordenada Z (El láser no tiene Z). Tampoco está habilitado el icono de "Configuración de material en Bruto"

## Herramientas

En la esquina superior izquierda se encuentra el panel de herramientas de selección y dibujo. Con ellas se pueden crear rectángulos, círculos, lineas, elipses, triángulos, polígonos, polilineas (cerradas o abiertas) y Texto. Cada una de estas pormas tienen sus propiedades específicas en el panel Inspector de la derecha.

  <img src="../../help_images/tools.png" alt="Herramientas" width="180">

## Acciones principales
- Dibujar primitivas (rectángulos, círculos, líneas, elipses, polilineas, triangulos, Polígonos)
- Añadir texto
- Añadir imágenes incluso hacer una composición de varias junto con los objetos vectoriales
- Definir independientemente los parámetros de grabado de cada imagen mediante sus propiedades
- Definir parámetros globales para aquellos objetos vectoriales que no precisen parámetros independientes
- Definir independientemente los parámetros de cada objeto vectoriales mediante sus propiedades
- Reordenar los Objetos en el panel de Objetos que se utilizará para la generación del G-code
- Importar archivos DXF y SVG.
- Exportar a G-code o SVG
- Generar el "Frame" para ajuste del material en máquina
- Generar el G-code final. Al generar el G-code se salta a la pestaña del Visualizador para comprobar el resultado antes de lanzar el trabajo.
- Algunas funciones como radio en las esquinas de un objeto, solo están disponibles para los Path. Si lo desea, mediante el menú contextual puede convertir un objeto como el Texto en Path y de ese modo poder hacer offset y otras operaciones exclusivas para los Path.

- Ejemplo: Convertir texto en Path.

  <img src="../../help_images/text_to_path.png" alt="Texto a Path" width="500">

- Ejemplo: Desfase no manteniendo el original o manteniendo el original

  <img src="../../help_images/offset.png" alt="Desfase" width="500">

## Advertencias
- Advertencia de Fuera de Límites. Si algún punto sale fuera del área de trabajo, aparecerá Un diálogo indicando Fuera de Límites para que el usuario determine que hacer. También se añade un mensaje al comienzo de G-code.

## Biblioteca

Existe una biblioteca de formas, algunas de ellas son paramétricas como los piñones de cadena, engranajes y poleas de correa dentada. 

  <img src="../../help_images/library.png" alt="Diseñador" width="400">  

Estas formas tienen sus propiedades según Norma en el panel, en tamaño, forma de diente, número de dientes y diámetro de agujero. Si el valor del diámetro de agujero es "0" no se dibuja agujero. 
Si estas formas Standard se modifican mediante los pinzamientos, sus dimensiones ya no se corresponden con el estandar por lo que se desmarca la casilla de "Estandar" y se deshabilita la opción de modificar mediante el panel. Si se marca de nuevo la casilla "Estandar" la forma recupera los valores Estandar.

También hay otras formas como L, U, etc.

  <img src="../../help_images/gear.png" alt="Diseñador" width="320">
  <img src="../../help_images/sprocket.png" alt="Diseñador" width="320">
  <img src="../../help_images/timing_pulley.png" alt="Diseñador" width="320">

---
## Propiedades globales
  <img src="../../help_images/global_properties.png" alt="Propiedades Globales" width="600">

Pulsando el icono "Configuración de herramienta" se abre la ventana para la configuración Global de trabajo. Al pasar el puntero sobre los iconos de configuración del panel izquierdo se muestran sus descripciones. Esta Configuración se utilizará para todos los objetos vectoriales que tengan marcado el CheckBox "Usar Valores Globales" en las propiedades de objeto "Configuración Láser (Objeto)"

---
## Panel de Propiedades individuales de objeto

  <img src="../../help_images/individual_properties.png" width="300">
  
  En el panel lateral derecho, cuando se selecciona un objeto, aparecen sus propiedades:
        <li> Posición</li>
        <li> Tamaño</li>
        <li> Rotación</li>
        <li> Esquina (radio/redondeo)</li>
        <li> Operaciones Geométricas (desfase, chaflán)</li>
        <li> Propiedades CAM</li>
        <li> Configuración individual Láser (velocidad, potencia y pasadas) de un objeto determinado</li>

### Notas sobre Esquina y Chaflán
      - Para polilíneas (abiertas y cerradas), el redondeo de vértices se ajusta desde el panel Esquina usando Radius.
      - En objetos tipo Path, Radius (Esquina) y Chaflán son excluyentes para evitar geometrías duplicadas.
      - El valor de chaflán se aplica con medida real sobre la arista (por ejemplo, chaflán 10 = recorte de 10 mm por lado en una esquina de 90 grados).
---
## Panel de Objetos

  <img src="../../help_images/order_objects_1.png" width="300">
      - En el panel de objetos aparece la lista de objetos con:
        <li> Visibilidad del objeto Si/No. No se genera Gcode de los objetos ocultos</li>
        <li> Número de orden. Editable para reordenar los objetos</li>
        <li> Tipo de objeto (Rectángulo, Circulo, Path, etc.) e identificación #</li>
        <li> Nombre del Objeto. Editable por el usuario</li>
        <li> El número de orden se utiliza para la generación del Gcode. Los objetos se ejecutarán también en ese orden</li>
        <li> Nombre de grupo. Cuando se crea un grupo, aparece un identificador Gxxx en todos los objetos que forman parte de ese grupo</li>

  <img src="../../help_images/order_objects_2" width="300">
  <li> </li>

---
## Generador de Gcode y Frame

  <img src="../../help_images/gcode_frame.png" alt="Generador de Gcode y Frame" width="200">
  
- En el panel de la izquierda de Diseñador están los botones de "Generar G-Code" y "Marco". Después de terminar el diseño, es conveniente generar el perímetro del trabajo para poder enviar a la máquina y centrar el material. Una vez realizado este proceso, volver al diseñador para generar el G-Code definitivo mediante el botón. Una vez Generado, automáticamente saltará a la pestaña de Visualizador para comprobar como se realizará el trabajo. Si se está conforme, ir al Control de Máquina para lanzar el trabajo.

---
## Acciones principales en Modo CNC 3D
- En este modo se habilita la coordenada Z. **Esta coordenada es la dimensión a la que bajará la herramienta desde la cara superior del material**
- Definir parámetros globales para aquellos objetos vectoriales que no precisen parámetros independientes mediante el botón de "Configuración de material en bruto" y "Configuración de Herramienta". En el primero se abre un letrero de diálogo con las dimensiones del material, la altura de seguridad para la herramienta para los movimientos sin operar. En el segundo se abre un diálogo para introducir la velocidad de desplazamiento, las revoluciones de la herramienta, diametro y profundidad de pasada.
- Definir independientemente los parámetros de trabajo para cada objeto en el panel de propiedades, "Propiedades CAM". Cuando se utilizan los valores particulares de objeto, Cada pasada bajará el valor de "StepDown" de las "Propiedades CAM". En estas propiedades se pueden definir dos modos de trabajo; "Perfil" para trayectorias lineales y "Pocket" para superficies cerradas. en el caso de seleccionar "Pocket" se habilita la entrada de Paso lateral que es la que define la distancia horizontal entre cada pasada. Tambien se puede definir un angulo de pendiente para la herramienta. El modo Pocket solo funciona con la figura "Rectángulo".
- Para el trazado de figuras y piñones de cadena, despues de definir las dimensiones del objeto, hacer un offset exterior a la medida del radio de la herramienta para que la dimension final sea la deseada.
- Se habilita el icono de configuración de material en bruto  también se configura una altura de seguridad de pasada. Esta altura se suma al espesor del material y será la altura que cogerá la herramienta en su inicio y la que cogerá en los movimientos rápidos entre figuras.

  <img src="../../help_images/stock_settings.png" alt="Configuración de material en bruto" width="400">

- El resto es igual que en el Modo 2D
- **IMPORTANTE:** Los objetos que no tengan cota Z o tengan cota Z=0 se trazan en la cota superior del material ya que la cota Z siempre se considera en modo 3D hacia abajo.

- En las propiedades particulares del objeto hay tres check para definir por donde se quiere llevar la herramienta respecto del objeto, puede ser centrada, por el Interior o por el Exterior. Al marcar Interior o Exterior, se traza un offset del objeto a una distancia que es el radio de la herramienta definida en la configuración de herramienta. Esta línea se ve a puntos y será la que se usará para la generación del G-code

  <img src="../../help_images/cam1" width="600">

  <img src="../../help_images/cam2" width="600"><

  <img src="../../help_images/cam3" width="300">

---
  
## Operaciones Booleanas, Simetrias, Alineación de objetos y Mascara Raster

<img src="../../help_images/operations" width="500">

- **Estos iconos se habilitan o deshabilitan según la selección**

- Cuando se seleccionan varios objetos se pueden realizar operaciones Booleanas como Union, Diferencia e Intersección entre figuras.
- Las operaciones de Simetria se pueden realizar tanto de un objeto como varios, en Vertical y Horizontal.
- Varios objetos se pueden alinear por la derecha, izquierda, arriba, abajo y centrar Verticalmente y horizontalmente.
- El botón de máscara agrupa una imagen y un círculo, elipse, rectángulo, triángulo, polígono o polilínea cerrada de segmentos rectos que no estén agrupados. Las polilíneas abiertas y los trazados curvos no se pueden usar como máscaras. El lienzo y el código G láser muestran y graban solo el área recortada, sin grabar el contorno por separado. Se pueden desagrupar para restaurar y editar la imagen original. Los modificadores que producen contornos curvos y los rectángulos redondeados no se admiten para el grabado. La relación de máscara se guarda; el archivo de imagen original debe estar disponible al volver a abrir el proyecto. Las máscaras guardadas antes de esta función deben recrearse una vez.

  <img src="../../help_images/mask1" width="300">
  
  <img src="../../help_images/mask2" width="300">
  
- Al seleccionar el grupo de máscara se muestran los ajustes de grabado láser de la imagen.
- El grabado con máscara utiliza coordenadas de 0,01 mm y movimientos modales; los bordes de la máscara se redondean hacia el interior.
- El recorrido de aceleración de 2,5 mm con el láser apagado puede salir de la imagen; estos movimientos se comprueban contra los límites configurados de la máquina.

  
## Menú contextual

- Mediante click en el botón derecho del ratón habiendo seleccionado algún objeto, se muestran una serie de opciones de manipulación de objetos como;

### Seleccionando un solo objeto -->>
- Cortar
- Copiar
- Borrar
- Matriz
- Rotar
  ### Si es un Trazado  
- Divide
- Sombra (Si el trazado está cerrado)
- Convertir en rectángulo

### Seleccionando dos objetos (ademas de las anteriores) -->>

- Convertir a Path (Trazado)

### Dividir un Path
- Seleccionando un path se puede dividir por un vértice seleccionado. la división se realizará desde el inicio del path hasta ese vértice.
  <img src="../../help_images/divide.png" width="300">
  
  <img src="../../help_images/divide_1.png" width="300">

### Juntar dos Path
- Seleccionando dos path se pueden unir

  <img src="../../help_images/join_1.png" width="300">
  <img src="../../help_images/join_2.png" width="300">
  <img src="../../help_images/join.png" width="300">

### Sombreado interno de un Path cerrado
- Si tenemos un path que está cerrado podemos sombrearlo para grabarlo posteriormente como relleno de un área. Este sombreado se crea como un objeto independiente al que podremos asignar unas propiedades de velocidad y potencia de láser para conseguir un sombreado mas o menos intenso según la potencia asignada.

  <img src="../../help_images/shade.png" width="300">
  <img src="../../help_images/shade_1.png" width="300">
  
- El resultado al generar el gcode con sombreado y sin sombreado es el siguiente;

  <img src="../../help_images/shade_2.png" width="350">
  <img src="../../help_images/shade_3.png" width="350">
  
## Visualización de Rejilla y Snap
- En el panel izquierdo, en la parte inferior está la sección de Visualización que controla la rejilla y su espaciado
- Debajo está el ajuste forzado del cursor y su umbral. Al pasar el puntero sobre el control del umbral se muestra su unidad; los valores usan el sistema de unidades configurado.


---
## Relacionado
[Visualizador](help:visualizer)
[Control de Máquina](help:machine_control)
[Índice](help:index)

