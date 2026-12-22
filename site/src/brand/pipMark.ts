/**
 * Small-size Pip, drawn for 16–32 px. The engraved mark in the app is a
 * different drawing: feather cuts and a hairline crest collapse at nav size.
 *
 * viewBox 0 0 32 32. Crest, beak, tail, feet and perch are filled shapes with
 * a minimum thickness that still holds at 16 px. The eye is an even-odd hole.
 */
export const pipMarkViewBox = "0 0 32 32";

export const pipMarkPath = `
M 6.4 17.0
C 6.0 13.8 6.8 11.4 8.6 9.8
L 3.6 8.2
C 5.4 7.2 8.2 7.0 10.4 7.5
C 10.6 4.6 12.8 3.6 15.4 3.8
C 15.6 1.2 21.0 0.8 21.4 3.6
C 21.6 5.4 20.0 6.2 18.8 5.4
C 19.4 3.2 16.4 3.0 16.2 4.6
C 21.8 4.8 24.8 7.8 25.2 11.2
L 29.6 10.8
L 26.6 12.8
C 29.8 17.8 27.4 24.0 21.2 25.6
L 21.0 26.8
L 24.8 26.4
C 26.0 26.2 26.4 27.6 25.2 28.0
L 9.2 28.8
C 8.0 29.0 7.6 27.6 8.6 27.0
L 14.0 26.4
L 14.4 25.4
C 9.8 24.6 7.0 21.2 6.6 17.8
L 3.8 18.8
C 4.6 17.8 5.4 17.2 6.4 17.0
Z
M 15.8 12.2
a 2.7 2.7 0 1 0 5.4 0
a 2.7 2.7 0 1 0 -5.4 0
Z
`;
