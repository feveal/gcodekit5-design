# Designer

The Designer has two distinct working modes: "2D Laser" and "3D CNC." You can access these in two ways: via the "File" menu in the Designer by selecting "New 2D" or "New 3D," or by choosing the "Machine Type" using the icons on the left-hand panel.

In 2D Laser mode, the Z-coordinate does not exist and is therefore disabled. This mode is primarily used for laser engraving and cutting. Within it, you can create and edit objects using built-in tools, or import vector designs such as DXF and SVG files. You can also import images (JPG, PNG, TIFF, etc.) for engraving purposes. 

        Laser Mode                    CNC Mode
  <img src="../../help_images/modes.png" alt="Laser Mode and CNC" width="300">

  <img src="../../help_images/designer.png" alt="Designerr" width="700">
  
- Depending on the selected mode, certain functions may be enabled or disabled; for example, in 3D CNC mode, raster images cannot be imported. In Laser mode, the Z-coordinate is not enabled (as the laser does not have a Z-axis). Similarly, the "Raw Material Setup" icon is also disabled.

## Tools

The selection and drawing tool panel is located in the top-left corner. These tools allow you to create rectangles, circles, lines, ellipses, triangles, polygons, polylines (open or closed), and text. Each of these shapes has its own specific properties, which can be adjusted in the "Inspector" panel on the right.

<img src="../../help_images/tools.png" alt="Tools" width="180">

## Key Tool Functions
- Draw primitives (rectangles, circles, lines, ellipses, polylines, triangles, polygons)
- Add text
- Add images—including creating compositions that combine multiple images with vector objects
- Define engraving parameters for each image individually via its properties
- Define global parameters for vector objects that do not require individual settings
- Define parameters for each vector object individually via its properties
- Reorder objects in the "Objects" panel (this order is used when generating G-code)
- Import DXF and SVG files
- Export to G-code or SVG.
- Generate a "frame" for material positioning on the machine.
- Generate the final G-code. Upon generation, the interface automatically switches to the "Visualizer" tab, allowing you to verify the result before starting the job.
- Certain features, such as rounding the corners of an object, are only available for paths. If you wish, you can use the context menu to convert an object—such as text—into a path, thereby enabling offset operations and other functions exclusive to paths.

- Example: Convert text to a path.

<img src="../../help_images/text_to_path.png" alt="Texto a Path" width="500">

- Example: Mismatch not maintaining the original or maintaining the original

<img src="../../help_images/offset.png" alt="Desfase" width="500">

## Warnings
- Out-of-Bounds Warning. If any point falls outside the work area, a dialog box indicating "Out of Bounds" will appear, allowing the user to decide how to proceed. A message is also added to the beginning of the G-code.

## Library

There is a library of shapes, some of which are parametric—such as chain sprockets, gears, and timing belt pulleys. 

<img src="../../help_images/library.png" alt="Designer" width="400">

These shapes have properties based on industry standards, which can be adjusted in the panel—including size, tooth profile, number of teeth, and bore diameter. If the bore diameter is set to "0," no hole is drawn.
If these standard shapes are modified using the on-screen handles, their dimensions will no longer conform to the standard; consequently, the "Standard" checkbox is automatically unchecked, and the option to modify the shape via the panel is disabled. If the "Standard" checkbox is re-enabled, the shape reverts to its original standard values.

Other shapes, such as L-profiles, U-profiles, etc., are also available. 

<img src="../../help_images/gear.png" alt="Designer" width="320">
<img src="../../help_images/sprocket.png" alt="Designer" width="320">
<img src="../../help_images/timing_pulley.png" alt="Designer" width="320">

---
## Global Properties

<img src="../../help_images/global_properties.png" alt="Global Properties" width="600">

Clicking the "Tool Configuration" icon opens the window for global job settings. Hovering the pointer over the configuration icons in the left-hand panel displays their descriptions. These settings will apply to all vector objects that have the "Use Global Values" checkbox selected within their "Laser Settings (Object)" properties.

---
## Individual Object Properties Panel

<img src="../../help_images/individual_properties.png" width="300">

When an object is selected, its properties appear in the right-hand side panel:
<li> Position</li>
<li> Size</li>
<li> Rotation</li>
<li> Corner (radius/rounding)</li>
<li> Geometric operations (offset, chamfer)</li>
<li> CAM properties</li>
<li> Individual laser settings (speed, power, and passes) for a specific object</li>

### Notes on Corners and Chamfers
- For polylines (open or closed), vertex rounding is adjusted in the "Corner" panel using the "Radius" setting. 
- For "Path" objects, the "Radius" (corner) and "Chamfer" settings are mutually exclusive to prevent redundant geometry. 
- The chamfer value represents the actual measurement along the edge (e.g., a chamfer value of 10 results in a 10 mm cutback on each side of a 90-degree corner).
---
## Objects Panel

<img src="../../help_images/order_objects_1.png" width="300">

- The objects panel displays a list of objects, including:
<li> Object visibility (Yes/No). G-code is not generated for hidden objects.</li>
<li> Order number (editable, allowing you to reorder objects)</li>
<li> Object type (Rectangle, Circle, Path, etc.) and ID number</li>
<li> Object name (editable by user)</li>
<li> The order number is used for G-code generation; objects will also be processed in this sequence</li>
<li> Group name: When a group is created, a "Gxxx" identifier appears on all objects belonging to that group</li>

<img src="../../help_images/order_objects_2" width="300">

<li> </li>

---
## G-code Generator and Frame

<img src="../../help_images/gcode_frame.png" alt="G-code Generator and Frame" width="200">

- On the left-hand panel of the Designer, you will find the "Generate G-Code" and "Frame" buttons. Once your design is complete, it is advisable to generate the work perimeter; this can be sent to the machine to help center your material. After this step, return to the Designer to generate the final G-code using the designated button. Once generated, the software will automatically switch to the "Visualizer" tab, where you can review how the job will be executed. If everything looks correct, proceed to the "Machine Control" section to launch the job.

---
## Key Actions in 3D CNC Mode
- In this mode, the Z-coordinate is enabled. **This coordinate represents the depth to which the tool will descend from the top surface of the material.**
- Use the "Raw Material Settings" and "Tool Settings" buttons to define global parameters for any vector objects that do not require individual settings. The first option opens a dialog box for entering material dimensions and the "safety height" (the height at which the tool moves when not actively cutting). The second option opens a dialog box for specifying feed rate, tool spindle speed, diameter, and depth per pass.
- You can also define specific working parameters for each object individually via the "CAM Properties" panel. When using object-specific values, the tool will descend by the "StepDown" amount specified in the "CAM Properties" for each pass. Within these properties, you can choose between two operating modes; "Profile" is used for linear paths, while "Pocket" is used for closed shapes. Selecting "Pocket" enables the "Stepover" (lateral pass) setting, which defines the horizontal distance between each pass. You can also specify a slope angle for the tool. The "Pocket" mode only works with the "Rectangle" shape.
- When tracing shapes or chain sprockets, after defining the object's dimensions, apply an outward offset equal to the tool's radius to ensure the final dimensions are as desired.
- The "Stock Settings" (raw material configuration) icon is available, where you can also set a "safety height" (clearance height). This height is added to the material thickness; it determines the height at which the tool starts, as well as the height it maintains during rapid movements between shapes. 

<img src="../../help_images/stock_settings.png" alt="Stock Settings" width="400">

- All other aspects are the same as in 2D Mode.
- **IMPORTANT:** Objects that lack a Z-coordinate, or have a Z-coordinate of 0, are traced at the top surface of the material, as the Z-coordinate in 3D mode is always measured downwards.

- In the object's specific properties, there are three checkboxes to define the tool's path relative to the object: centered, inside, or outside. Selecting "Inside" or "Outside" creates an offset from the object at a distance equal to the tool's radius (as defined in the tool settings). This line appears as a series of dots and is the one that will be used to generate the G-code. 

<img src="../../help_images/cam1" width="600">

<img src="../../help_images/cam2" width="600"><

<img src="../../help_images/cam3" width="300">

## Boolean Operations, Mirror, Object Alignment, and Raster Mask

<img src="../../help_images/operations" width="500">

- **These icons are enabled or disabled based on your selection.**

- When multiple objects are selected, you can perform Boolean operations—such as Union, Difference, and Intersection—between the shapes.
- Symmetry operations (flipping) can be applied to one or more objects, either vertically or horizontally.
- Multiple objects can be aligned to the left, right, top, or bottom, or centered both vertically and horizontally.
- The mask toolbar button groups one ungrouped image with an ungrouped circle, ellipse,
rectangle, triangle, polygon or closed straight-line polyline. Open polylines and
curved paths cannot be used as masks.
- The canvas and laser G-code clip the image; the boundary is not engraved separately.
- Ungroup them to restore and edit the original. Curved boundary modifiers and rounded
rectangles are not supported for engraving. Saving preserves the mask relationship;
the original image file must remain available when reopening the project.
- Projects saved before mask persistence require the mask to be recreated once.

  <img src="../../help_images/mask1" width="300">
  
  <img src="../../help_images/mask2" width="300">
  
- Selecting the mask group shows the image's laser engraving settings.
Masked scans use 0.01 mm coordinates and modal moves; mask edges are rounded inward.
- The 2.5 mm laser-off overscan may extend beyond the image; configured machine limits
are checked for these moves.

## Context menu

- Right-clicking while an object is selected displays a series of object manipulation options, such as:

### When a single object is selected -->>
- Cut
- Copy
- Delete
- Array
- Rotate
### If it is a Path
- Split
- Hatch (if the path is closed)
- Convert to rectangle

### When two objects are selected (in addition to the above) -->>

- Convert to Path

### Splitting a Path
- A path can be split at a selected vertex. The split will occur from the start of the path up to that vertex. 

<img src="../../help_images/divide.png" width="300">

<img src="../../help_images/divide_1.png" width="300">

### Joining two Paths
- Two paths can be joined together.

<img src="../../help_images/join_1.png" width="300">
<img src="../../help_images/join_2.png" width="300">
<img src="../../help_images/join.png" width="300">

### Internal Shading of a Closed Path
- If you have a closed path, you can apply shading to it, which will then be engraved as a filled area. This shading is created as an independent object, to which you can assign specific laser speed and power settings to achieve varying degrees of shading intensity. 

<img src="../../help_images/shade.png" width="300">
<img src="../../help_images/shade_1.png" width="300">

- The following shows the result of generating G-code with and without shading:

<img src="../../help_images/shade_2.png" width="350">
<img src="../../help_images/shade_3.png" width="350">

## Grid and Snap Settings
- In the lower part of the left-hand panel, you will find the "Visualization" section, which controls the grid and its spacing.
- Below this is the cursor snap setting and its threshold. Hovering the pointer over the threshold control displays its unit of measurement; the values ​​used correspond to the currently configured unit system.


---
## Related
[Visualizer](help:visualizer)
[Machine Control](help:machine_control)
[Index](help:index)
