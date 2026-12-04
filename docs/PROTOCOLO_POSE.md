# Protocolo de pose VR (VRP1 y VRG1)

Dos bloques de memoria compartida entre `viper_vr_host.dll` (la parte de las gafas, que Darner
carga desde `%LOCALAPPDATA%\darner\mods`) y el mod `viper_vr` (la parte del juego). Los dos los
**crea el host** cuando Darner hace su ventana de imagen. Como el juego corre dentro del proceso
de Darner, el mod los abre con `OpenFileMappingW` + `MapViewOfFile` (resueltos con
`viper::host::resolve_proc`).

Los dos usan un seqlock. Escritura: `seq += 1` (impar) → campos → `seq += 1` (par). Lectura: leer
`seq`, si es impar reintentar; leer campos; releer `seq` y descartar si cambió.

## VRP1: la pose de la cabeza (`Local\ViperVrPose`, 128 bytes)

Lo **escribe** el host en cada fotograma de las gafas (72 a 120 por segundo) y lo **lee** el mod
en cada llamada del hook.

| Offset | Tipo     | Campo        | Notas |
|-------:|----------|--------------|-------|
| 0      | u32      | magic        | `0x31505256` ("VRP1") |
| 4      | u32      | version      | 1 |
| 8      | u32      | seq          | seqlock; par y distinto de 0 cuando hay pose. Identifica la pose |
| 12     | u32      | flags        | bit0 orientación válida, bit1 posición válida, bit2 AER activo (sin uso), bit3 FOV válido |
| 16     | u64      | time_us      | microsegundos desde que empezó la sesión de las gafas |
| 24     | f32 x4   | orient       | cuaternión OpenXR (x, y, z, w): +X derecha, +Y arriba, -Z delante |
| 40     | f32 x3   | pos          | metros, espacio LOCAL de OpenXR |
| 52     | f32      | ipd          | metros |
| 56     | f32 x4   | fov_left     | campo de visión con que debe dibujar el juego: angleLeft, angleRight, angleUp, angleDown (radianes). El mod usa `angleUp - angleDown` como FOV vertical (entre 60 y 120 grados) |
| 72     | f32 x4   | fov_right    | igual que fov_left |
| 88     | u32      | eye          | 0 (reservado para AER) |
| 92     | u32      | frame        | contador de fotogramas de las gafas |
| 96     | 32 bytes | reservado    | a cero |

Si `seq` no cambia en 500 ms, o falta el bit0, el mod considera que no hay gafas.

Conversión a ejes del juego (x derecha, y delante, z arriba): `game = (x, -z, y)`.

## VRG1: lo que hizo el mod (`Local\ViperVrGame`, 64 bytes)

Lo **escribe** el mod (v0.3 o posterior) cada vez que gira la cámara y lo **lee** el host en cada
`Present` de Darner. Con esto el host enseña cada imagen del juego con la pose de cabeza con que
se dibujó, y pasa a pantalla plana cuando el mod no está girando la cámara con la cabeza.

| Offset | Tipo     | Campo        | Notas |
|-------:|----------|--------------|-------|
| 0      | u32      | magic        | `0x31475256` ("VRG1"), lo pone el host |
| 4      | u32      | version      | 1 |
| 8      | u32      | seq          | seqlock |
| 12     | u32      | flags        | bit0: la cámara del mod está en pantalla y esta llamada la giró con una pose de las gafas |
| 16     | u32      | applied_seq  | el `seq` de VRP1 de la pose aplicada (0: ninguna) |
| 20     | u32      | calls        | cuenta las llamadas que giraron la cámara |
| 24     | f32      | fov_deg      | FOV vertical puesto a la cámara, en grados |
| 28     | 36 bytes | reservado    | a cero |

Si `calls` no cambia en 500 ms, el host considera que el mod no está girando la cámara.

El host guarda lo leído en cada `Present` y a la imagen que se presenta le asigna lo que leyó
`delay_frames` presentaciones antes (ajuste del host): es lo que tarda el juego en enseñar lo que
el mod giró.
