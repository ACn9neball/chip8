use std::fs::read;

const FONTSET: [u8; 80] = [
    0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
    0x20, 0x60, 0x20, 0x20, 0x70, // 1
    0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
    0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
    0x90, 0x90, 0xF0, 0x10, 0x10, // 4
    0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
    0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
    0xF0, 0x10, 0x20, 0x40, 0x40, // 7
    0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
    0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
    0xF0, 0x90, 0xF0, 0x90, 0x90, // A
    0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
    0xF0, 0x80, 0x80, 0x80, 0xF0, // C
    0xE0, 0x90, 0x90, 0x90, 0xE0, // D
    0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
    0xF0, 0x80, 0xF0, 0x80, 0x80, // F
];

struct Emulator {
    memory: [u8; 4096],    // RAM
    v: [u8; 16],           // General Purpose Registers
    i: u16,                // Index Register
    pc: u16,               // Program Counter
    stack: [u16; 16],      // Call Stack
    sp: u8,                // Stack Pointer
    delay_timer: u8,       // Delay Timer
    sound_timer: u8,       // Sound Timer
    display: [bool; 2048], // Display Buffer
    keypad: [bool; 16],    //Keypad State
}

impl Emulator {
    fn new() -> Self {
        let mut chip = Self {
            memory: [0; 4096],
            v: [0; 16],
            i: 0,
            pc: 0x200,
            stack: [0; 16],
            sp: 0,
            delay_timer: 0,
            sound_timer: 0,
            display: [false; 2048],
            keypad: [false; 16],
        };

        for i in 0..80 {
            chip.memory[i + 80] = FONTSET[i];
        }

        chip
    }

    fn load_rom(&mut self, path: &str) {
        let file: Vec<u8> = read(path).expect("Unable to read file");
        if file.len() <= (4096 - 0x200) {
            for i in 0..file.len() {
                self.memory[0x200 + i] = file[i];
            }
        } else {
            panic!("ROM file too large");
        }
    }

    fn cycle(&mut self) {
        let high_byte: u8 = self.memory[self.pc as usize];
        let low_byte: u8 = self.memory[(self.pc + 1) as usize];
        let opticode = merge_bytes(high_byte, low_byte);
        self.pc += 2;
        let nibbles = individul_nibble(opticode);
        match nibbles {
            (0x0, 0x0, 0xE, 0x0) => self.display = [false; 2048],
            (0x1, _, _, _) => self.pc = last_three_nibbles(opticode),
            (0x6, _, _, _) => self.v[nibbles.1 as usize] = last_two_nibbles(opticode),
            (0x7, _, _, _) => {
                let v = self.v[nibbles.1 as usize];
                self.v[nibbles.1 as usize] = v.wrapping_add(low_byte);
            }
            (0xA, _, _, _) => self.i = last_three_nibbles(opticode),
            (0xD, _, _, _) => {
                let start_x: usize = (self.v[nibbles.1 as usize] % 64) as usize;
                let start_y: usize = (self.v[nibbles.2 as usize] % 32) as usize;
                self.v[0xF] = 0;
                for row in 0..nibbles.3 {
                    let sprite_byte = self.memory[(self.i as usize) + row as usize];
                    let read_bits = read_bits(sprite_byte);
                    for col in 0..8 {
                        let screen_x = start_x + col;
                        let screen_y = start_y + (row as usize);
                        if screen_x < 64 && screen_y < 32 {
                            if read_bits[col] == true {
                                let idx: usize = screen_y * 64 + screen_x;
                                if self.display[idx] {
                                    self.v[0xF] = 1;
                                }
                                self.display[idx] ^= true;
                            }
                        }
                    }
                }
            }
            (_, _, _, _) => println!("Failed"),
        }
    }
}

fn main() {
    let mut game = Emulator::new();
    game.load_rom("IBM Logo.ch8");
    for _ in 0..30 {
        game.cycle();
    }

    for y in 0..32 {
        for x in 0..64 {
            if game.display[y * 64 + x] {
                print!("#");
            } else {
                print!(" ");
            }
        }
        println!()
    }
}

fn merge_bytes(high_byte: u8, low_byte: u8) -> u16 {
    let mut one_ans: u16 = high_byte as u16;
    let two_ans: u16 = low_byte as u16;
    one_ans = one_ans << 8;
    one_ans | two_ans
}

fn last_three_nibbles(bit: u16) -> u16 {
    bit & 0x0FFF
}

fn last_two_nibbles(bit: u16) -> u8 {
    (bit & 0x00FF) as u8
}

fn individul_nibble(bit: u16) -> (u8, u8, u8, u8) {
    let first_nibble = ((bit & 0xF000) >> 12) as u8;
    let second_nibble = ((bit & 0x0F00) >> 8) as u8;
    let third_nibble = ((bit & 0x00F0) >> 4) as u8;
    let forth_nibble = (bit & 0x000F) as u8;
    (first_nibble, second_nibble, third_nibble, forth_nibble)
}

fn read_bits(bit: u8) -> [bool; 8] {
    let mut bits = [false; 8];
    for i in 0..8 {
        let ans = bit & (0x80 >> i);
        if ans != 0 {
            bits[i] = true;
        }
    }

    bits
}
