// All four scenes share a 1024 x 542 artboard. Reset the seed on every paint
// so the preview, the full-size image and later DPI changes keep the same trees.
function draw(c, name, width, height) {
    c.reset();
    c.scale(width / 1024, height / 542);
    let seed = 173 + ["jade", "ember", "luna"].indexOf(name) * 729;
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
    if (name === "mountains") {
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
