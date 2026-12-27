// All scenes share a 1024 x 542 artboard. Reset the seed on every paint
// so the preview, the full-size image and later DPI changes keep the same trees.
function draw(c, name, width, height) {
    c.reset();
    c.scale(width / 1024, height / 542);
    const seeds =
        {jade : 173, ember : 902, luna : 1631, beacon : 2360, harvest : 3089, aurora : 1050776649};
    let seed = seeds[name] || 173;
    const pi = Math.PI, sin = Math.sin, cos = Math.cos;
    function rand() {
        seed = seed * 16807 % 2147483647;
        return seed / 2147483647;
    }
    function grad(y, h, cols) {
        let g = c.createLinearGradient(0, y, 0, h);
        cols.forEach((col, k) => g.addColorStop(k / (cols.length - 1), col));
        return g;
    }
    function fill(f) {
        c.fillStyle = f;
        c.fill();
    }
    function rect(f, x, y, w, h) {
        c.fillStyle = f;
        c.fillRect(x, y, w, h);
    }
    function sky(cols, stop) {
        rect(grad(0, stop, cols), 0, 0, 1024, 542);
    }
    function disk(x, y, r, f) {
        c.beginPath();
        c.arc(x, y, r, 0, 2 * pi);
        fill(f);
    }
    function poly(f, p) {
        c.beginPath();
        c.moveTo(p[0], p[1]);
        for (let i = 2; i < p.length; i += 2) c.lineTo(p[i], p[i + 1]);
        c.closePath();
        fill(f);
    }
    function glow(x, y, r, col, alpha) {
        let g = c.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, col);
        g.addColorStop(1, "rgba(255,240,200,0)");
        c.globalAlpha = alpha;
        disk(x, y, r, g);
        c.globalAlpha = 1;
    }
    function birds(f, x, y, marks) {
        marks.forEach(m => {
            c.save();
            c.translate(x + m[0], y + m[1]);
            c.rotate(m[3]);
            c.scale(m[2], m[2]);
            c.beginPath();
            c.moveTo(-9, -3);
            c.quadraticCurveTo(-3, -3.7, 0, 0);
            c.quadraticCurveTo(4, -4, 10, -3.6);
            c.quadraticCurveTo(3, -2.3, 0, 2);
            c.quadraticCurveTo(-3, -1.8, -9, -3);
            fill(f);
            c.restore();
        });
    }
    function wisp(f, x, y, w, h) {
        c.save();
        c.translate(x, y);
        c.scale(w, h);
        c.beginPath();
        c.moveTo(0, 0);
        c.bezierCurveTo(.15, -.03, .25, -.88, .38, -.49);
        c.bezierCurveTo(.46, -.63, .49, -1.25, .62, -.82);
        c.bezierCurveTo(.70, -.58, .70, -.43, .76, -.45);
        c.bezierCurveTo(.87, -.5, .93, -.13, 1, -.08);
        c.bezierCurveTo(.76, .09, .25, .15, 0, 0);
        fill(f);
        c.restore();
    }
    function noise(x, seedVal) {
        let k = Math.floor(x), t = x - k;
        function v(z) {
            let a = sin(z * 127.1 + seedVal * 45.3) * 43758.545;
            return 2 * (a - Math.floor(a)) - 1;
        }
        return v(k) * (1 - t) + v(k + 1) * t;
    }
    function profile(p, rough, phase) {
        let ys = [], j = 0;
        for (let x = 0; x <= 1024; x++) {
            while (j + 4 < p.length && p[j + 2] < x) j += 2;
            let t = (x - p[j]) / (p[j + 2] - p[j]), u = t * .63 + .37 * t * t * (3 - 2 * t);
            let z = p[j + 1] + u * (p[j + 3] - p[j + 1]);
            ys.push(
                z +
                rough *
                    (noise(x / 29, phase) * .52 + noise(x / 11, phase + 8) * .36 +
                     noise(x / 4, phase + 1) * .19 + noise(x / 1.9, phase + 5) * .08));
        }
        return ys;
    }
    function layer(ys, f, base) {
        c.beginPath();
        c.moveTo(0, base);
        for (let x = 0; x <= 1024; x++) c.lineTo(x, Math.min(base, ys[x]));
        c.lineTo(1024, base);
        c.closePath();
        fill(f);
    }
    function ridge(p, rough, f, base = 550) {
        const a = profile(p, rough, rand() * 50);
        layer(a, f, base);
        return a;
    }
    function pine(x, y, h, f) {
        let w = h * (.13 + .054 * rand());
        c.beginPath();
        c.moveTo(x, y - h);
        for (let s = 1; s <= 2; s++) {
            let d = s === 1 ? 1 : -1;
            for (let j = 0; j < 7; j++) {
                let k = s === 1 ? j : 6 - j, v = (.26 + .118 * k), b = w * v * (.83 + .3 * rand());
                if (s === 1) {
                    c.lineTo(x + d * b, y - h * (1 - v + .055));
                    c.lineTo(x + d * b * .53, y - h * (1 - v + .09));
                } else {
                    c.lineTo(x + d * b * .53, y - h * (1 - v + .09));
                    c.lineTo(x + d * b, y - h * (1 - v + .055));
                }
            }
            if (s === 1) {
                c.lineTo(x + 1, y - h * .07);
                c.lineTo(x + 1, y + 2);
                c.lineTo(x - 1, y + 2);
                c.lineTo(x - 1, y - h * .07);
            }
        }
        c.closePath();
        fill(f);
    }
    function forest(ys, f, min, max, h) {
        for (let i = min; i < max; i += 2 + Math.floor(rand() * 5)) {
            let scale = .22 + .78 * rand() * rand();
            pine(i, ys[i] + 2, h * scale * (.75 + .25 * cos(.074 * i)), f);
        }
    }
    function ripple(x, y, w, h, f) {
        c.beginPath();
        c.moveTo(x - w, y);
        c.quadraticCurveTo(x, y - h, x + w, y);
        c.quadraticCurveTo(x, y + h, x - w, y);
        fill(f);
    }
    // Curved silhouettes traced from the left edge to the right edge.
    function sweep(f, y, segments) {
        c.beginPath();
        c.moveTo(0, y);
        for (const a of segments)
            c.bezierCurveTo(a[0], a[1], a[2], a[3], a[4], a[5]);
        c.lineTo(1024, 546);
        c.lineTo(0, 546);
        c.closePath();
        fill(f);
    }
    function cloud(x, y, s, sun, shade) {
        c.save();
        c.translate(x, y);
        c.scale(s, s);
        c.beginPath();
        c.moveTo(-178, 0);
        c.bezierCurveTo(-150, -4, -120, -2, -99, -8);
        c.bezierCurveTo(-97, -15, -82, -17, -71, -16);
        c.bezierCurveTo(-64, -33, -47, -38, -31, -34);
        c.bezierCurveTo(-28, -54, -3, -69, 19, -57);
        c.bezierCurveTo(34, -54, 42, -42, 45, -34);
        c.bezierCurveTo(61, -38, 72, -30, 78, -18);
        c.bezierCurveTo(103, -20, 106, -12, 117, -8);
        c.bezierCurveTo(154, -5, 167, -3, 192, -1);
        c.bezierCurveTo(113, 3, -69, 6, -178, 0);
        fill(grad(-57, 4, [ sun, shade ]));
        c.restore();
    }
    function cottage(x, y, s, wall, roof, window) {
        c.save();
        c.translate(x, y);
        c.scale(s, s);
        rect(wall, -23, -19, 42, 20);
        poly(wall, [ -24, -18, -13, -31, -1, -18 ]);
        poly(roof, [ -28, -16, -14, -33, 9, -33, 24, -16, -2, -16, -14, -29, -24, -16 ]);
        rect(roof, 6, -37, 4, 10);
        rect(window, -19, -15, 9, 9);
        rect(roof, -15, -15, 1, 9);
        rect(roof, -19, -11, 9, 1);
        rect(roof, -7, -13, 6, 14);
        rect(window, 4, -12, 4, 6);
        rect(window, 11, -12, 4, 6);
        c.restore();
    }

    if (name === "beacon") {
        // A white lighthouse and a winding inlet on the Atlantic coast.
        sky([ "#63b4df", "#95d7eb", "#cbeced", "#fff5dc" ], 300);
        glow(165, 144, 150, "#fffac4", .37);
        disk(165, 144, 40, "#fff9d6");
        cloud(49, 217, 1.12, "#fffdf3", "#e7f2ee");
        cloud(930, 128, .94, "#fffff5", "#e2f3ee");
        cloud(756, 197, .52, "#f9f9e7", "#edf6ed");
        wisp("#f7f8e9", 100, 235, 250, 12);
        wisp("#eef8ee", 599, 171, 126, 6);
        birds("#326987", 241, 137, [
            [ 0, 0, .86, -.18 ], [ 40, -18, .62, .2 ], [ 20, 13, .43, -.12 ], [ -19, 17, .38, .25 ]
        ]);
        birds("#43829c", 752, 147, [ [ 0, 0, .8, .18 ], [ 24, -9, .46, -.06 ] ]);
        rect(grad(289, 542, [ "#54b5cf", "#159ebc", "#0d95b4", "#06628a" ]), 0, 289, 1024, 253);
        ridge(
            [
                0,   231, 47,  237, 101, 253, 139, 252, 174,  268,
                201, 265, 248, 281, 270, 286, 345, 294, 1024, 350
            ],
            4, "#94c6cb", 290);
        poly("#629eac",
             [ 0, 253, 46, 251, 73, 263, 91, 261, 133, 271, 139, 291, 188, 295, 218, 305, 0, 305 ]);
        poly("#438b9f", [ 0, 280, 66, 281, 80, 292, 80, 304, 95, 309, 31, 320, 0, 321 ]);
        wisp("#85bfcb", 535, 289, 99, 9);
        for (let k = 0; k < 113; k++) {
            const x = rand() * 1024, y = 290 + rand() * rand() * 172;
            ripple(x, y, 5 + rand() * 47, .35 + rand() * 1.2, "rgba(190,253,245,.35)");
        }
        for (let k = 0; k < 75; k++) {
            const t = rand();
            ripple(185 + (rand() - .5) * (72 + 249 * t), 291 + t * 110, 2 + rand() * 15,
                   .5 + rand() * 1.1, "rgba(255,254,209,.82)");
        }
        // A lone sloop on the open water.
        c.save();
        c.translate(-149, 34);
        poly("#27516a", [ 275, 348, 310, 348, 305, 353, 282, 353 ]);
        poly("#fff7d8", [ 293, 316, 293, 346, 275, 346 ]);
        poly("#fffbef", [ 296, 323, 307, 345, 296, 345 ]);
        ripple(292, 355, 25, .9, "#8cdeea");
        c.restore();
        // Translucent surf on the sunlit sand.
        sweep(grad(380, 542, [ "#2fc3ca", "#77ddd4", "#2cadbf" ]), 424,
              [ [ 145, 468, 224, 429, 424, 460 ], [ 680, 499, 644, 384, 1024, 369 ] ]);
        sweep("#a5e8d6", 485,
              [ [ 220, 514, 302, 458, 428, 476 ], [ 692, 514, 668, 397, 1024, 378 ] ]);
        sweep("#e3fff0", 506,
              [ [ 184, 518, 301, 471, 428, 490 ], [ 725, 533, 691, 408, 1024, 383 ] ]);
        sweep("#eab978", 513,
              [ [ 190, 527, 325, 480, 437, 497 ], [ 741, 533, 692, 418, 1024, 388 ] ]);
        sweep("#ffdc9a", 535,
              [ [ 250, 514, 357, 495, 485, 513 ], [ 732, 542, 752, 423, 1024, 402 ] ]);
        for (let k = 0; k < 30; k++) {
            const x = rand() * 610;
            ripple(x, 437 + rand() * 32 + 17 * sin(x / 99), 4 + rand() * 15, .7, "#cfefe6");
        }
        // Layered rocky headland.
        poly("#33778c", [
            560, 369, 597, 357,  650, 348,  666, 325, 705, 315, 737, 311, 793, 307, 853,
            270, 937, 260, 1024, 276, 1024, 392, 929, 415, 829, 407, 733, 385, 677, 382
        ]);
        poly("#25556d", [
            648, 355,  704, 332, 727, 353, 786, 349, 839, 292, 920, 289, 1024,
            331, 1024, 423, 925, 424, 788, 390, 713, 386, 689, 373, 650, 371
        ]);
        poly("#9e7768",
             [ 719, 331, 761, 307, 810, 284, 858, 279, 862, 334, 843, 348, 829, 379, 757, 376 ]);
        poly("#dba478", [
            748, 323, 806, 288, 845, 285, 822, 309, 815, 344,
            795, 350, 784, 364, 776, 336, 767, 337, 769, 318
        ]);
        poly("#efc990", [ 788, 306, 810, 285, 832, 285, 802, 321, 794, 345 ]);
        poly("#e4ad70", [ 906, 349, 930, 280, 984, 280, 1024, 318, 1024, 352, 945, 380 ]);
        poly("#845d5e",
             [ 950, 345, 972, 323, 982, 354, 1005, 306, 1024, 308, 1024, 387, 925, 393 ]);
        poly("#345368", [
            678, 371, 706, 352, 750,  350, 777,  369, 838, 371, 859, 339, 908, 355,
            935, 373, 994, 358, 1024, 378, 1024, 434, 923, 427, 877, 407, 783, 394
        ]);
        poly("#317c64", [
            680, 322, 707, 310, 738, 311,  760, 297,  797, 290, 835, 272, 881,
            269, 930, 273, 988, 253, 1024, 258, 1024, 308, 979, 296, 949, 295,
            910, 315, 860, 292, 819, 295,  778, 308,  749, 318, 710, 315
        ]);
        poly("#87ae64", [
            748, 312,  795, 289, 838, 269, 903, 271, 975, 256, 1024,
            261, 1024, 272, 962, 270, 908, 288, 837, 278, 809, 293
        ]);
        poly("#ffe3a3", [
            853, 270, 914, 270, 936, 266, 927, 271, 877, 276,
            869, 280, 919, 286, 890, 286, 845, 279, 865, 274
        ]);
        // Lantern room, windward stripe and shaded side.
        const lx = 854;
        c.save();
        c.translate(lx, 269);
        const slate = "#23465b", vermilion = "#e2553c";
        poly("#fff7df", [ -16, 3, -9, -79, 9, -79, 17, 3 ]);
        poly("#bfdae1", [ 3, -79, 9, -79, 17, 3, 5, 3 ]);
        poly(vermilion, [ -11, -57, 11, -57, 13, -37, -13, -37 ]);
        poly("#a83c35", [ 4, -57, 11, -57, 13, -37, 5, -37 ]);
        rect(slate, -14, -83, 28, 5);
        rect(slate, -9, -98, 18, 15);
        rect("#ffe29b", -6, -96, 12, 12);
        rect(slate, -1, -97, 2, 13);
        poly(vermilion, [ -13, -97, 0, -108, 13, -97 ]);
        rect(slate, -1, -114, 2, 8);
        disk(0, -108, 2, slate);
        rect(slate, -15, -88, 30, 1.4);
        for (let x = -14; x <= 14; x += 7)
            rect(slate, x, -88, 1, 6);
        for (const y of [-69, -52, -30])
            rect(slate, -4, y, 4, 7);
        rect(slate, -6, -14, 8, 17);
        c.restore();
        cottage(891, 272, .86, "#fff1d3", "#bb4932", "#40617c");
        for (const [x, y, w] of [[ 562, 373, 63 ], [ 679, 384, 102 ], [ 780, 399, 80 ],
                                 [ 859, 411, 97 ], [ 938, 428, 110 ]]) {
            ripple(x, y, w, 2, "#e3fff0");
            ripple(x - 9, y + 5, w * .6, 1, "#7bd5dc");
        }
        poly(
            "#244f62",
            [ 0, 406, 47, 424, 78, 449, 151, 469, 181, 490, 200, 492, 242, 524, 284, 544, 0, 544 ]);
        poly(
            "#226d64",
            [ 0, 386, 41, 415, 95, 424, 109, 463, 151, 471, 181, 504, 214, 517, 258, 543, 0, 543 ]);
        for (let k = 0; k < 165; k++) {
            const x = rand() * 212, y = 403 + x * .67 + rand() * 51;
            disk(x, y, 3 + rand() * 12, [ "#246b59", "#287c60", "#3f9464", "#5eac60" ][k % 4]);
        }
        for (let k = 0; k < 57; k++) {
            const x = rand() * 190, y = 430 + x * .57 + rand() * 51;
            disk(x, y, 1 + rand() * 2, k % 4 ? "#ffd36c" : "#ffe9a3");
        }
        sweep("#10495a", 464, [
            [ 70, 474, 91, 542, 238, 542 ], [ 340, 555, 753, 560, 918, 517 ],
            [ 970, 502, 1001, 468, 1024, 476 ]
        ]);

    } else if (name === "harvest") {
        // Warm air over a patchwork valley.
        sky([ "#c2b3d0", "#ebb8b5", "#ffd69e", "#ffebad" ], 316);
        glow(839, 187, 178, "#fff184", .58);
        disk(839, 187, 53, "#fff3b9");
        wisp("#ffeed3", 85, 183, 249, 9);
        wisp("#ffe2bf", 15, 161, 221, 15);
        wisp("#ffe8c5", 660, 154, 201, 8);
        wisp("#ffeac5", 869, 207, 200, 16);
        birds("#8b5659", 735, 179,
              [ [ 0, 0, .8, 0 ], [ -24, -19, .51, .15 ], [ 28, -9, .45, -.24 ] ]);
        function balloon(x, y, s, dark, body, light) {
            c.save();
            c.translate(x, y);
            c.scale(s, s);
            const line = "#744140";
            poly(line, [ -10, 34, -5, 53, -4, 53, -8, 34, 8, 34, 4, 53, 5, 53, 10, 34 ]);
            poly(line, [ -6, 51, 6, 51, 5, 58, -5, 58 ]);
            rect("#986046", -6.7, 50, 13.4, 2.5);
            function gore(l, r, color) {
                c.beginPath();
                c.moveTo(0, -48);
                c.bezierCurveTo(l * .56, -48, l, -35, l, -13);
                c.bezierCurveTo(l, 10, l * .36, 26, l * .24, 38);
                c.lineTo(r * .24, 38);
                c.bezierCurveTo(r * .36, 26, r, 10, r, -13);
                c.bezierCurveTo(r, -35, r * .56, -48, 0, -48);
                fill(color);
            }
            gore(-40, 40, dark);
            gore(-33, 34, light);
            gore(-23, 24, body);
            gore(-9, 9, light);
            c.beginPath();
            c.moveTo(-39, -22);
            c.bezierCurveTo(-44, -1, -30, 14, -9, 38);
            c.lineTo(10, 38);
            c.bezierCurveTo(10, 31, 29, 16, 33, 8);
            c.bezierCurveTo(10, 18, -27, 6, -39, -22);
            fill("rgba(111,47,56,.2)");
            rect(dark, -10, 37, 20, 4);
            c.restore();
        }
        balloon(150, 143, 1.16, "#80364c", "#b44946", "#fff1b6");
        balloon(258, 146, .32, "#ad6449", "#dd7940", "#ffe4a8");
        balloon(910, 121, .59, "#70516b", "#915065", "#ffdeab");
        balloon(968, 185, .25, "#bf6351", "#cb704d", "#fff2c8");
        ridge(
            [
                0,   245, 93,  271, 174, 256, 315, 297, 442, 252,  510,
                273, 611, 243, 729, 276, 871, 249, 942, 259, 1024, 224
            ],
            5, grad(246, 351, [ "#d99181", "#ffc993" ]));
        ridge(
            [
                0,   277, 72,  303, 154, 291, 212, 316, 407, 286,  519,
                310, 646, 271, 705, 281, 781, 306, 961, 250, 1024, 253
            ],
            4, grad(277, 367, [ "#c06f64", "#efa465" ]));
        sweep("#bd6049", 304,
              [ [ 160, 272, 299, 307, 442, 354 ], [ 635, 405, 797, 272, 1024, 294 ] ]);
        sweep("#ed9e40", 300,
              [ [ 217, 321, 258, 330, 488, 375 ], [ 685, 417, 828, 275, 1024, 280 ] ]);
        sweep("#ffcc62", 316,
              [ [ 200, 318, 356, 363, 560, 380 ], [ 753, 391, 840, 350, 1024, 333 ] ]);
        function poplar(x, y, h, color) {
            c.beginPath();
            c.moveTo(x, y - h);
            c.bezierCurveTo(x - h * .085, y - h * .94, x - h * .147, y - h * .15, x - h * .045,
                            y - h * .10);
            c.lineTo(x, y);
            c.lineTo(x + h * .038, y - h * .085);
            c.bezierCurveTo(x + h * .141, y - h * .22, x + h * .045, y - h * .92, x, y - h);
            fill(color);
        }
        for (let i = 0; i < 11; i++) {
            const x = 46 + i * 20;
            poplar(x, 319 + .111 * (x - 69), 16 + rand() * 20, "#9d4f3d");
        }
        sweep("#d58336", 410,
              [ [ 235, 470, 499, 348, 660, 338 ], [ 805, 329, 913, 295, 1024, 324 ] ]);
        sweep("#f6b746", 433,
              [ [ 369, 480, 532, 362, 731, 348 ], [ 921, 335, 852, 290, 1024, 309 ] ]);
        sweep("#ffe184", 420,
              [ [ 289, 477, 545, 341, 754, 348 ], [ 933, 354, 883, 292, 1024, 327 ] ]);
        const row = [
            [ 783, 347, 34 ], [ 818, 343, 55 ], [ 839, 338, 70 ], [ 915, 318, 52 ],
            [ 934, 313, 70 ], [ 964, 311, 37 ]
        ];
        for (const [x, y, h] of row) {
            ripple(x - h * .39, y - 1, h * .5, 2.6, "#c38630");
            poplar(x, y, h, "#6f5534");
        }
        cottage(900, 322, .91, "#f1ae54", "#a14730", "#503634");
        cottage(870, 334, 1.12, "#fff3c0", "#ae402a", "#623333");
        poplar(897, 328, 47, "#64422c");
        poplar(850, 340, 28, "#69432e");
        sweep("#bb6333", 344,
              [ [ 159, 381, 376, 352, 540, 402 ], [ 738, 461, 950, 342, 1024, 322 ] ]);
        sweep("#df8e28", 369,
              [ [ 171, 350, 347, 375, 533, 411 ], [ 775, 460, 880, 358, 1024, 352 ] ]);
        sweep(grad(370, 534, [ "#eda332", "#ffda62", "#cc691b" ]), 365,
              [ [ 216, 356, 321, 421, 573, 426 ], [ 809, 431, 946, 372, 1024, 365 ] ]);
        // A pale lane snakes down from the farmhouse.
        c.beginPath();
        c.moveTo(862, 332);
        c.bezierCurveTo(789, 336, 778, 347, 814, 349);
        c.bezierCurveTo(976, 351, 873, 376, 828, 382);
        c.bezierCurveTo(674, 405, 539, 395, 495, 429);
        c.bezierCurveTo(471, 447, 630, 466, 602, 543);
        c.lineTo(764, 543);
        c.bezierCurveTo(814, 477, 424, 429, 701, 410);
        c.bezierCurveTo(944, 392, 973, 347, 830, 346);
        c.bezierCurveTo(791, 346, 810, 337, 862, 334);
        fill("#fff0ad");
        // Sunlit treetops, then a darker foreground with ears of wheat.
        function grove(x, y, w, h, colors) {
            for (let i = 0; i < 40; i++) {
                const u = rand(), v = rand();
                disk(x + u * w, y + v * 19 - h * sin(pi * u), 7 + rand() * 12,
                     colors[i % colors.length]);
            }
        }
        grove(-45, 382, 183, 36, [ "#c24d26", "#d65b1c", "#bd4222", "#ef7422" ]);
        grove(840, 456, 248, 47, [ "#b63e2c", "#e35e21", "#ed7c23", "#da4f20" ]);
        for (const [x, y, h] of [[ 65, 415, 115 ], [ 92, 419, 92 ], [ 155, 433, 77 ],
                                 [ 174, 434, 55 ], [ 942, 459, 116 ], [ 969, 445, 83 ],
                                 [ 1001, 449, 144 ]])
            poplar(x, y, h, "#6d3931");
        sweep("#bd5224", 375,
              [ [ 156, 388, 263, 497, 432, 504 ], [ 642, 513, 858, 468, 1024, 425 ] ]);
        sweep("#df6722", 398,
              [ [ 187, 435, 300, 500, 449, 511 ], [ 620, 524, 862, 478, 1024, 452 ] ]);
        sweep("#90322e", 436,
              [ [ 267, 480, 324, 562, 552, 549 ], [ 736, 538, 874, 468, 1024, 450 ] ]);
        sweep("#542638", 474,
              [ [ 163, 490, 251, 545, 447, 556 ], [ 781, 566, 911, 511, 1024, 479 ] ]);
        for (let i = 0; i < 120; i++) {
            const x = rand() * 1024, y = 481 + rand() * 48 + 82 * sin(pi * x / 1024);
            const h = 14 + rand() * 48, d = 3 + rand() * 10;
            const f = i % 5 === 0 ? "#ffc357" : i % 3 === 1 ? "#ec922d" : "#c3652c";
            poly(f, [ x - 3, 550, x + d, y - h, x - 1.6, 550 ]);
            poly(f, [
                x + d - 1, y - h + 6, x + d - 2, y - h - 4, x + d + 3, y - h - 13, x + d + 3,
                y - h - 3
            ]);
        }

    } else if (name === "aurora") {
        sky([ "#100e35", "#1e2455", "#254575", "#357b90", "#68bba6" ], 328);
        // Two contours describe a folded silk ribbon. Vary the distance between
        // them along its length so each fold narrows and gently opens out.
        function silk(edge, high, stops, power) {
            const g = c.createLinearGradient(edge[0], 0, edge[edge.length - 2], 0);
            stops.forEach((color, i) => g.addColorStop(i / (stops.length - 1), color));
            function contour(t) {
                return edge.map((v, i) => v + t * (high[i] - v));
            }
            function trace(a) {
                c.moveTo(a[0], a[1]);
                for (let i = 2; i < a.length; i += 6)
                    c.bezierCurveTo(a[i], a[i + 1], a[i + 2], a[i + 3], a[i + 4], a[i + 5]);
            }
            for (let i = 0; i < 80; i++) {
                const t = i / 80;
                const a = contour(t - .034), b = contour(t + .029);
                c.beginPath();
                trace(a);
                c.lineTo(b[b.length - 2], b[b.length - 1]);
                for (let j = b.length - 4; j >= 4; j -= 6)
                    c.bezierCurveTo(b[j], b[j + 1], b[j - 2], b[j - 1], b[j - 4], b[j - 3]);
                c.closePath();
                c.globalAlpha = power * (.185 * Math.pow(1 - t, 2) + .149 * Math.exp(-t * t * 85));
                fill(g);
            }
            c.globalAlpha = 1;
        }
        glow(160, 91, 237, "#5862de", .28);
        glow(807, 52, 206, "#7358d7", .23);
        silk([ -42, 211, 138, 196, 127, 112, 274, 81, 397, 55, 327, 19, 550, -31 ],
             [ -42, 65, 132, 12, 192, 84, 276, 42, 349, 5, 301, -28, 550, -106 ],
             [ "#377efa", "#8368ff", "#ab75fa", "#857dff", "#583ac2" ], 1.05);
        silk([ 518, -57, 654, -20, 744, -15, 842, 73, 910, 134, 973, 119, 1090, 139 ],
             [ 518, -92, 651, -85, 746, -48, 860, -30, 947, -8, 1004, -22, 1090, 18 ],
             [ "rgba(54,64,187,0)", "#517ee6", "#856bfb", "#c788fc", "#4a6be0" ], .76);
        silk([ 590, -13, 733, -38, 790, 121, 931, 71, 987, 51, 1036, 43, 1097, 28 ],
             [ 590, -25, 730, -51, 788, -35, 909, -12, 977, 1, 1043, -13, 1097, -38 ],
             [ "rgba(48,176,248,0)", "#3d87fa", "#4bd2de", "#7df4ee", "#7ca9ff" ], .54);
        silk([ -49, 129, 205, 274, 111, 108, 278, 100, 376, 95, 417, 26, 581, -38 ],
             [ -49, -108, 147, 125, 137, 79, 265, 47, 361, 23, 443, -73, 581, -101 ],
             [ "#4495ef", "#37d4de", "#81ffda", "#47dbf6", "#6499ff", "rgba(101,95,250,0)" ], 1.33);
        silk([ -49, 161, 69, 156, 102, 61, 204, 90, 324, 124, 312, 60, 421, 3 ],
             [ -49, 53, 81, 89, 113, 38, 217, 67, 313, 96, 303, 62, 421, -55 ],
             [ "rgba(29,164,255,0)", "#427dcd", "#85ffdf", "#75d8fe", "rgba(99,109,215,0)" ], .64);
        c.globalAlpha = 1;
        for (let i = 0; i < 265; i++) {
            const x = rand() * 1024, y = rand() * rand() * 260;
            c.globalAlpha = .18 + .74 * rand();
            disk(x, y, .28 + rand() * .7, "#f7fff9");
        }
        c.globalAlpha = 1;
        for (const [x, y, r] of [[ 224, 118, 3 ], [ 95, 63, 2.3 ], [ 901, 77, 3.7 ],
                                 [ 764, 130, 2.1 ], [ 380, 62, 1.8 ], [ 635, 83, 2.3 ],
                                 [ 701, 161, 2.4 ]]) {
            glow(x, y, r * 3, "#a3feff", .33);
            poly("#e1fff4", [
                x, y - r * 1.4, x + r * .21, y - r * .19, x + r, y, x + r * .2, y + r * .21, x,
                y + r * 1.4, x - r * .2, y + r * .2, x - r, y, x - r * .19, y - r * .19
            ]);
        }
        poly("#d2ffff", [ 716, 138, 789, 101, 719, 139 ]);
        glow(719, 139, 7, "#c1efff", .48);
        ridge(
            [
                0,   217, 66,  238, 135, 211, 226, 269, 258, 254, 317, 294, 402, 252,  462,
                275, 490, 262, 562, 287, 601, 275, 671, 259, 706, 221, 761, 272, 1024, 227
            ],
            8, grad(207, 324, [ "#3c7391", "#66a7ad" ]));
        const ice = profile(
            [
                0,   234, 52,  271, 141, 257, 196, 272, 201, 287, 249,  297, 314, 288,
                366, 320, 486, 282, 525, 311, 611, 282, 669, 259, 693,  267, 748, 232,
                781, 226, 849, 169, 875, 194, 888, 192, 953, 248, 1024, 193
            ],
            7, 13);
        layer(ice, grad(170, 320, [ "#245279", "#427990" ]), 366);
        function iceFace(l, r, edge, col) {
            c.beginPath();
            c.moveTo(l, ice[l]);
            for (let k = l; k <= r; k++)
                c.lineTo(k, ice[k]);
            for (let k = 0; k < edge.length; k += 2)
                c.lineTo(edge[k], edge[k + 1]);
            c.closePath();
            fill(col);
        }
        iceFace(705, 951,
                [
                    897, 223, 881, 235, 866, 209, 844, 218, 848, 200, 820,
                    221, 823, 211, 794, 231, 785, 224, 748, 248, 755, 236
                ],
                "#76b4c4");
        iceFace(739, 849, [ 838, 188, 821, 195, 808, 213, 782, 227, 766, 239, 762, 232 ],
                "#c1f2e4");
        iceFace(849, 925, [ 884, 213, 884, 202, 873, 209, 857, 185, 861, 210 ], "#5892ad");
        iceFace(968, 1024, [ 1024, 212, 989, 228, 998, 215 ], "#9fd9d9");
        poly("#32668a", [ 850, 169, 879, 231, 849, 207, 830, 213 ]);
        poly("#a4e0d6", [ 850, 169, 840, 212, 822, 234, 829, 210, 799, 237 ]);
        ridge(
            [
                0,   240, 127, 247, 182, 263, 276, 305, 332, 306, 382, 325, 499,  306,
                561, 329, 672, 297, 768, 295, 822, 267, 856, 279, 915, 245, 1024, 228
            ],
            5, "#225275", 355);
        rect(grad(326, 542, [ "#6dbfbf", "#3c97aa", "#236184", "#0b2c52" ]), 0, 326, 1024, 216);
        for (let i = 0; i < 172; i++) {
            const t = rand(), x = rand() * 1024;
            c.globalAlpha = .13 + rand() * .26;
            ripple(x, 327 + 194 * t, 3 + rand() * 48, .4 + rand() * 1.05, "#9fe6e3");
        }
        c.globalAlpha = 1;
        for (let i = 0; i < 140; i++) {
            const t = rand(), x = 584 + 86 * sin(t * 5) + (rand() - .5) * (371 + 78 * t);
            c.globalAlpha = .12 + rand() * .2;
            ripple(x, 333 + t * 209, 5 + rand() * 63, .5 + rand() * 2, "#4cffca");
        }
        c.globalAlpha = 1;
        const east = ridge(
            [
                0, 390, 490, 353, 589, 333, 716, 307, 796, 309, 870, 285, 923, 288, 976, 265, 1024,
                261
            ],
            4, "#174564", 335);
        forest(east, "#174564", 615, 1025, 22);
        const shore = ridge(
            [
                0,   267, 85,  291, 139, 302, 215, 302, 274, 326,  321,
                329, 425, 335, 471, 345, 531, 370, 698, 405, 1024, 428
            ],
            3, "#163955", 344);
        forest(shore, "#163955", 0, 375, 34);
        const west = ridge(
            [
                0, 312, 64, 323, 134, 333, 203, 335, 242, 344, 271, 350, 349, 353, 413, 376, 1024,
                421
            ],
            2, "#092640", 356);
        forest(west, "#092640", 0, 114, 46);
        forest(west, "#092640", 182, 273, 38);
        for (const [x, h] of [[ 6, 150 ], [ 34, 113 ], [ 61, 62 ], [ 87, 88 ], [ 103, 71 ],
                              [ 202, 64 ], [ 229, 47 ], [ 251, 58 ], [ 268, 37 ]])
            pine(x, west[x] + 4, h, "#092640");
        poly("#87d1cd",
             [ 0, 341, 92, 326, 145, 328, 198, 334, 183, 338, 163, 336, 112, 335, 75, 345 ]);
        cottage(145, 333, 1.29, "#723e39", "#0d2339", "#ffbd5d");
        poly("#cbefeb", [ 108, 311, 126, 289, 159, 289, 175, 310, 144, 309, 127, 294 ]);
        rect("#17283a", 153, 284, 6, 14);
        wisp("rgba(159,212,210,.43)", 149, 284, 34, 5);
        wisp("rgba(159,212,210,.29)", 161, 278, 45, 6);
        glow(132, 319, 44, "#ffae40", .52);
        glow(157, 321, 23, "#ff8731", .41);
        ripple(210, 357, 171, 1.6, "#6fbad1");
        ripple(791, 338, 149, 1.3, "#92d8dc");
        for (let i = 0; i < 46; i++) {
            const t = rand();
            c.globalAlpha = .92 - .79 * t;
            ripple(142 + (rand() - .5) * (28 + t * 97), 356 + t * 94, 2 + rand() * 14, 1.1,
                   "#ffce79");
        }
        c.globalAlpha = 1;
        const front = ridge(
            [
                0,   404, 47,  426, 135, 459, 225, 466, 305, 510, 406,  559,
                510, 603, 704, 548, 800, 479, 902, 459, 960, 410, 1024, 387
            ],
            5, "#081c36");
        for (const [x, h] of [[ 7, 173 ], [ 33, 88 ], [ 66, 50 ], [ 898, 76 ], [ 929, 118 ],
                              [ 966, 167 ], [ 1001, 110 ], [ 1022, 230 ]])
            pine(x, front[x] + 8, h, "#081c36");
        forest(front, "#081c36", 0, 192, 26);
        forest(front, "#081c36", 767, 1024, 27);
        poly("#102d4b",
             [ 0, 452, 84, 470, 147, 481, 232, 508, 276, 523, 202, 514, 88, 501, 35, 477, 0, 475 ]);
        poly("#143450",
             [ 804, 503, 849, 476, 917, 464, 996, 421, 1024, 410, 1024, 428, 973, 452, 908, 474 ]);
    } else if (name === "mountains") {
        const skyGradient = c.createLinearGradient(0, 0, 0, 542);
        skyGradient.addColorStop(0, "#86b5dd");
        skyGradient.addColorStop(0.56, "#ffe0c0");
        skyGradient.addColorStop(1, "#518ca6");
        rect(skyGradient, 0, 0, 1024, 542);
        disk(813, 212, 48, "#fff1c4");
        ["#a59db1", "#7587a0", "#466a85", "#244863"].forEach((color, i) => {
            const points = [];
            for (let x = 0; x <= 1024; ++x) {
                points.push(
                    270 + i * 60 + 46 * sin(0.009 * x + i * 3) + 23 * cos(0.02 * x + i) + 5 * cos(x * 0.115) +
                    3 * sin(x * 0.263) + 2 * cos(x * 0.71));
            }
            layer(points, color, 542);
        });
    } else if (name === "jade") {
        sky(["#79bfc1", "#b3dcd2", "#f5edc8"], 299);
        glow(205, 192, 174, "#fff6b6", .4);
        disk(205, 192, 42, "#fff9d8");
        wisp("rgba(255,255,231,.48)", -44, 204, 317, 11);
        wisp("rgba(255,255,240,.36)", 696, 159, 257, 10);
        birds("#508988", 742, 196, [[0, 0, .95, -.14], [28, -13, .68, .2], [47, -4, .49, .1]]);
        ridge(
            [
                0,   223, 90,  198, 170, 246, 243, 234, 321, 254, 413, 220, 460,  239,
                561, 278, 635, 241, 683, 250, 774, 215, 858, 260, 950, 205, 1024, 213
            ],
            13, grad(205, 310, ["#a1c4b8", "#e1e8cc"]));
        ridge(
            [
                0,   244, 73,  226, 153, 277, 242, 310, 340, 288, 438, 267, 494, 289,  527,
                283, 607, 307, 698, 280, 759, 257, 838, 282, 917, 224, 978, 195, 1024, 201
            ],
            15, grad(198, 343, ["#6daaa3", "#96c6b6", "#dce5c9"]));
        rect(grad(349, 542, ["#95c7af", "#64a996", "#398981"]), 0, 350, 1024, 200);
        ridge(
            [
                0,   236, 52,  270, 104, 257, 151, 296, 201, 282, 277, 328, 358, 305,  430,
                315, 495, 343, 585, 354, 683, 311, 739, 314, 834, 284, 902, 306, 1024, 250
            ],
            7, grad(252, 356, ["#4d9794", "#95c7af"]), 356);
        ridge(
            [
                0,   237, 83,  264, 154, 316, 209, 305, 289, 333,  339,
                352, 397, 360, 483, 365, 500, 370, 630, 389, 1024, 390
            ],
            8, grad(244, 377, ["#267d7d", "#559f92", "#8bc0aa"]), 379);
        ridge(
            [
                0,   493, 290, 453, 460, 399, 524, 387, 582, 370,  652,
                355, 737, 334, 791, 319, 834, 331, 933, 288, 1024, 252
            ],
            7, grad(260, 400, ["#257675", "#5ba193", "#80b9a4"]), 399);
        let l = ridge(
            [
                0,   327, 83,  355, 176, 383, 236, 377, 332,  402,
                416, 427, 501, 447, 532, 452, 572, 482, 1024, 599
            ],
            6, grad(337, 468, ["#176566", "#31877d", "#509789"]), 469);
        forest(l, "#216e6d", 0, 125, 25);
        c.beginPath();
        c.moveTo(552, 351);
        c.bezierCurveTo(476, 357, 617, 360, 540, 367);
        c.bezierCurveTo(414, 379, 295, 392, 454, 413);
        c.bezierCurveTo(755, 453, 491, 456, 176, 552);
        c.lineTo(495, 552);
        c.bezierCurveTo(831, 441, 788, 443, 501, 403);
        c.bezierCurveTo(349, 383, 573, 379, 588, 368);
        c.bezierCurveTo(603, 357, 505, 358, 571, 351);
        c.closePath();
        fill(grad(351, 542, ["#e1eccc", "#a4d9c4", "#72c3b9"]));
        ripple(481, 374, 13, 1, "#eff3ce");
        ripple(415, 386, 13, .9, "#fff5cf");
        ripple(472, 411, 16, 1, "#eff3ce");
        ripple(510, 414, 6, .65, "#eff3ce");
        ripple(633, 438, 23, 1, "#c3e9d3");
        ripple(609, 442, 10, .7, "#c3e9d3");
        let r = ridge(
            [0, 623, 490, 557, 720, 428, 748, 412, 791, 384, 821, 382, 923, 334, 1024, 306], 9,
            grad(305, 465, ["#165f63", "#38887d"]));
        forest(r, "#1a6266", 921, 1025, 32);
        ridge([0, 393, 115, 440, 170, 434, 244, 478, 325, 496, 403, 560, 1024, 620], 8, "#164f56");
        ridge([0, 880, 635, 550, 718, 503, 802, 477, 887, 403, 965, 414, 1024, 369], 9, "#174f55");
    } else if (name === "ember") {
        sky(["#9989ae", "#db94a2", "#ffa37f", "#ffcf92"], 331);
        glow(237, 235, 180, "#ffb152", .36);
        disk(237, 235, 52, "#ffefbb");
        wisp("rgba(255,218,183,.55)", -49, 222, 266, 9);
        wisp("rgba(255,211,180,.45)", 149, 262, 262, 7);
        wisp("rgba(255,197,174,.42)", 610, 183, 359, 10);
        wisp("rgba(255,204,175,.52)", 768, 192, 177, 4);
        birds("#7e5874", 355, 205, [[0, 0, .9, .08], [23, -14, .62, -.2], [-18, -12, .5, -.1]]);
        ridge(
            [
                0,   273, 45,  254, 122, 275, 218, 309, 260, 296, 319, 283, 398,  296,
                471, 268, 590, 248, 651, 267, 697, 259, 820, 287, 933, 230, 1024, 217
            ],
            7, "#df8d82", 337);
        ridge(
            [
                0,   286, 51,  276, 163, 321, 261, 328, 352, 312, 395, 302, 457,  316,
                541, 298, 638, 278, 704, 282, 766, 258, 847, 264, 933, 233, 1024, 259
            ],
            7, "#b6727d", 337);
        ridge(
            [
                0,   300, 56,  296, 132, 326, 273, 357, 520, 338, 642, 305,  701,
                307, 722, 286, 774, 282, 808, 269, 862, 287, 947, 261, 1024, 212
            ],
            5, "#885675", 337);
        rect(grad(330, 542, ["#ffbb8c", "#ed9392", "#9b7296"]), 0, 330, 1024, 215);
        for (let k = 0; k < 80; k++) {
            let t = rand(), y = 331 + t * 200;
            ripple(rand() * 1024, y, 4 + rand() * 45, rand() * .8 + .4, "rgba(255,218,184,.29)");
        }
        for (let k = 0; k < 56; k++) {
            let t = k / 56, x = 237 + (rand() - .5) * (15 + t * 118);
            ripple(
                x, 331 + Math.pow(t, 1.6) * 186, (.4 + rand()) * (36 - 24 * t), .65 + rand() * 1.8,
                "rgba(255,235,162,.84)");
        }
        ridge(
            [0, 261, 31, 267, 68, 295, 115, 311, 134, 326, 177, 344, 185, 357, 212, 373, 1024, 540], 4,
            "#875370", 347);
        ridge(
            [
                0,   580, 510, 414, 585, 369, 604, 354, 656, 338, 692,  333,
                710, 321, 768, 305, 831, 307, 865, 281, 955, 276, 1024, 252
            ],
            5, "#664568", 366);
        ridge(
            [0, 630, 667, 406, 732, 394, 785, 360, 810, 357, 848, 330, 954, 308, 1024, 273], 6, "#4f3b60",
            396);
        const hull = "#53364f";
        poly(hull, [383, 411, 419, 411, 414, 415, 390, 415]);
        poly("#fff0cd", [401, 374, 401, 408, 385, 408]);
        poly("#ffe1b8", [403, 381, 403, 408, 416, 408]);
        rect(hull, 401, 372, 1.15, 39);
        ripple(402, 418, 19, 1.4, "#b46e78");
        ripple(402, 422, 12, 1, "#fac9a4");
        ripple(400, 425, 6, .8, "#f9be9a");
        ridge(
            [0, 349, 65, 368, 76, 400, 132, 421, 156, 458, 192, 461, 235, 487, 311, 502, 385, 548, 1024, 700],
            7, "#453652");
        ridge(
            [
                0,   700, 510, 580, 638, 532, 688, 509, 762,  494,
                810, 468, 848, 459, 886, 429, 948, 420, 1024, 379
            ],
            9, "#352f4e");
    } else {
        sky(["#182847", "#354d85", "#6972ac", "#ad91bd", "#edb2b0"], 352);
        for (let i = 0; i < 114; i++) {
            let x = rand() * 1024, y = rand() * rand() * 245;
            if ((x - 800) * (x - 800) + (y - 127) * (y - 127) < 3200) continue;
            c.globalAlpha = (.25 + .63 * rand()) * (1 - y / 365);
            disk(x, y, .35 + rand() * .78, "#e7f6ff");
        }
        c.globalAlpha = 1;
        function sparkle(x, y, r) {
            poly("#f7ebda", [
                x, y - r, x + r * .17, y - r * .15, x + r * .73, y, x + r * .17, y + r * .15, x, y + r,
                x - r * .17, y + r * .15, x - r * .73, y, x - r * .17, y - r * .15
            ]);
        }
        sparkle(176, 103, 3.3);
        sparkle(701, 177, 2.5);
        sparkle(939, 69, 3.1);
        glow(800, 127, 94, "#bbcafa", .16);
        c.beginPath();
        c.arc(800, 127, 37, .29, pi + 1.51);
        c.bezierCurveTo(772, 114, 802, 152, 835.455, 137.58);
        fill("#fff4cc");
        ridge(
            [
                0,   241, 85,  199, 174, 271, 243, 239, 318, 295, 373, 269, 499,  319,
                565, 282, 638, 298, 708, 246, 778, 282, 892, 223, 987, 255, 1024, 224
            ],
            9, "#867fac");
        let ice = profile(
            [
                0,   243, 63,  267, 125, 210, 155, 213, 194, 158, 241,  217, 259,  211, 323, 290,
                351, 281, 419, 323, 465, 297, 486, 307, 563, 346, 616,  315, 676,  331, 729, 296,
                774, 249, 790, 254, 847, 196, 894, 240, 920, 222, 1001, 267, 1024, 261
            ],
            10, 62);
        layer(ice, "#566296", 550);
        function cap(l, r, shape, f) {
            c.beginPath();
            c.moveTo(l, ice[l]);
            for (let x = l; x <= r; x++) c.lineTo(x, ice[x]);
            for (let i = 0; i < shape.length; i += 2) c.lineTo(shape[i], shape[i + 1]);
            c.closePath();
            fill(f);
        }
        cap(84, 284,
            [
                244, 230, 252, 244, 210, 210, 211, 225, 191, 203, 162,
                238, 167, 215, 146, 228, 133, 221, 103, 247, 113, 230
            ],
            "#a8abd2");
        cap(192, 258, [237, 223, 230, 228, 213, 203, 219, 219, 202, 200], "#f1d4d8");
        cap(120, 157, [147, 221, 129, 214, 128, 221], "#ead0da");
        cap(749, 960,
            [
                914, 233, 894, 257, 888, 242, 877, 250, 853, 225, 824,
                254, 830, 234, 807, 256, 811, 248, 779, 268, 772, 258
            ],
            "#a5a6cf");
        cap(790, 848, [838, 220, 815, 239, 824, 222], "#ebd2dd");
        ridge(
            [
                0,   248, 67,  284, 115, 267, 168, 303, 203, 284, 247, 306, 297, 310, 387, 354,  474,
                333, 508, 350, 558, 348, 646, 363, 737, 319, 797, 324, 867, 277, 926, 298, 1024, 236
            ],
            10, "#424f80");
        ridge(
            [
                0,   293, 49,  308, 132, 358, 194, 342, 271, 376, 391, 366,  521,
                405, 618, 389, 730, 386, 801, 345, 853, 355, 930, 306, 1024, 319
            ],
            7, "#303f70");
        let mid = ridge(
            [
                0,   366, 82,  358, 171, 400, 261, 388, 398, 425, 469, 416,  541,
                453, 611, 460, 698, 414, 779, 397, 850, 373, 927, 385, 1024, 340
            ],
            6, "#24325a");
        forest(mid, "#24325a", 0, 1025, 23);
        let near = ridge(
            [
                0,   401, 90,  431, 179, 435, 253, 459, 402, 468, 489,  505,
                590, 521, 697, 508, 802, 480, 892, 459, 962, 417, 1024, 404
            ],
            9, "#151f3b");
        forest(near, "#151f3b", 0, 1025, 45);
        [[9, 98], [41, 59], [68, 85], [103, 47], [154, 59], [873, 63], [931, 72], [972, 134], [1006, 90]]
            .forEach(a => pine(a[0], near[a[0]] + 5, a[1], "#151f3b"));
    }
}
