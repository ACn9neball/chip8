use minifb::{Key, Scale, Window, WindowOptions};
use rand::random_range;
use rodio::{DeviceSinkBuilder, Player, Source, source::SineWave};
use std::{
    env::{self},
    fs::read,
};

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
const BUFFER_WIDTH: usize = 64;
const BUFFER_HEIGHT: usize = 32;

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
            (0x0, 0x0, 0xE, 0x0) => self.display = [false; 2048], // Clears screen
            (0x1, _, _, _) => self.pc = last_three_nibbles(opticode), // Jump to address NNN
            (0x6, _, _, _) => self.v[nibbles.1 as usize] = last_two_nibbles(opticode), // Set the register VX to NN
            (0x7, _, _, _) => {
                let v = self.v[nibbles.1 as usize];
                self.v[nibbles.1 as usize] = v.wrapping_add(low_byte);
            } // Add NN to VX and wrapped
            (0xA, _, _, _) => self.i = last_three_nibbles(opticode), // Set index register i to NNN
            (0xD, _, _, _) => {
                let start_x: usize = (self.v[nibbles.1 as usize] % (BUFFER_WIDTH as u8)) as usize;
                let start_y: usize = (self.v[nibbles.2 as usize] % (BUFFER_HEIGHT as u8)) as usize;
                self.v[0xF] = 0;
                for row in 0..nibbles.3 {
                    let sprite_byte = self.memory[(self.i as usize) + row as usize];
                    let read_bits = read_bits(sprite_byte);
                    for col in 0..8 {
                        let screen_x = start_x + col;
                        let screen_y = start_y + (row as usize);
                        if screen_x < BUFFER_WIDTH && screen_y < BUFFER_HEIGHT {
                            if read_bits[col] == true {
                                let idx: usize = screen_y * BUFFER_WIDTH + screen_x;
                                if self.display[idx] {
                                    self.v[0xF] = 1;
                                }
                                self.display[idx] ^= true;
                            }
                        }
                    }
                }
            } // Draw sprite with collisions
            (0x2, _, _, _) => {
                self.stack[self.sp as usize] = self.pc;
                self.sp += 1;
                self.pc = last_three_nibbles(opticode);
            } // Call subroutine
            (0x0, 0x0, 0xE, 0xE) => {
                self.sp -= 1;
                self.pc = self.stack[self.sp as usize];
            } // Return from subroutine
            (0x3, _, _, _) => {
                if self.v[nibbles.1 as usize] == last_two_nibbles(opticode) {
                    self.pc += 2;
                }
            } // Skipping next instruction
            (0x4, _, _, _) => {
                if self.v[nibbles.1 as usize] != last_two_nibbles(opticode) {
                    self.pc += 2;
                }
            } // Skipping next instruction
            (0x5, _, _, 0x0) => {
                if self.v[nibbles.1 as usize] == self.v[nibbles.2 as usize] {
                    self.pc += 2;
                }
            } // Skipping next instruction
            (0x9, _, _, 0x0) => {
                if self.v[nibbles.1 as usize] != self.v[nibbles.2 as usize] {
                    self.pc += 2;
                }
            } // Skipping next instruction
            (0x8, _, _, 0) => self.v[nibbles.1 as usize] = self.v[nibbles.2 as usize],
            (0x8, _, _, 1) => {
                self.v[nibbles.1 as usize] = self.v[nibbles.1 as usize] | self.v[nibbles.2 as usize]
            }
            (0x8, _, _, 2) => {
                self.v[nibbles.1 as usize] = self.v[nibbles.1 as usize] & self.v[nibbles.2 as usize]
            }
            (0x8, _, _, 3) => {
                self.v[nibbles.1 as usize] = self.v[nibbles.1 as usize] ^ self.v[nibbles.2 as usize]
            }
            (0x8, _, _, 4) => {
                let (sum, did_overflow) =
                    self.v[nibbles.1 as usize].overflowing_add(self.v[nibbles.2 as usize]);
                self.v[nibbles.1 as usize] = sum;
                if did_overflow {
                    self.v[0xF] = 1;
                } else {
                    self.v[0xF] = 0;
                }
            }
            (0x8, _, _, 5) => {
                let (diff, did_overflow) =
                    self.v[nibbles.1 as usize].overflowing_sub(self.v[nibbles.2 as usize]);
                self.v[nibbles.1 as usize] = diff;
                if did_overflow {
                    self.v[0xF] = 0;
                } else {
                    self.v[0xF] = 1;
                }
            }
            (0x8, _, _, 6) => {
                let lsb = self.v[nibbles.1 as usize] & 0x01;
                self.v[nibbles.1 as usize] >>= 1;
                self.v[0xF] = lsb;
            }
            (0x8, _, _, 7) => {
                let (diff, did_overflow) =
                    self.v[nibbles.2 as usize].overflowing_sub(self.v[nibbles.1 as usize]);
                self.v[nibbles.1 as usize] = diff;
                if did_overflow {
                    self.v[0xF] = 0;
                } else {
                    self.v[0xF] = 1;
                }
            }
            (0x8, _, _, 0xE) => {
                let msb = (self.v[nibbles.1 as usize] & 0x80) >> 7;
                self.v[nibbles.1 as usize] <<= 1;
                self.v[0xF] = msb;
            }
            (0x8, _, _, _) => println!("Failed"),
            (0xB, _, _, _) => self.pc = last_three_nibbles(opticode) + (self.v[0x0] as u16),
            (0xC, _, _, _) => {
                let random: u8 = random_range(0x0..=0xFF);
                self.v[nibbles.1 as usize] = random & last_two_nibbles(opticode);
            }
            (0xE, _, 0x9, 0xE) => {
                let keyid = self.v[nibbles.1 as usize] & 0x0F;
                if self.keypad[keyid as usize] {
                    self.pc += 2;
                }
            }
            (0xE, _, 0xA, 0x1) => {
                let keyid = self.v[nibbles.1 as usize] & 0x0F;
                if !self.keypad[keyid as usize] {
                    self.pc += 2;
                }
            }
            (0xF, _, 0x0, 0x7) => self.v[nibbles.1 as usize] = self.delay_timer,
            (0xF, _, 0x1, 0x5) => self.delay_timer = self.v[nibbles.1 as usize],
            (0xF, _, 0x1, 0x8) => self.sound_timer = self.v[nibbles.1 as usize],
            (0xF, _, 0x0, 0xA) => {
                let mut found = false;
                for i in 0..16 {
                    if self.keypad[i] {
                        found = true;
                        self.v[nibbles.1 as usize] = (i & 0x0F) as u8;
                        break;
                    }
                }
                if !found {
                    self.pc -= 2;
                }
            }
            (0xF, _, 0x1, 0xE) => self.i = self.i.wrapping_add(self.v[nibbles.1 as usize] as u16),
            (0xF, _, 0x2, 0x9) => {
                let digit = self.v[nibbles.1 as usize] & 0x0F;
                self.i = (digit as u16) * 5 + 0x050;
            }
            (0xF, _, 0x3, 0x3) => {
                let number = self.v[nibbles.1 as usize];
                let hundred: u8 = number / 100;
                let ten: u8 = (number - (hundred * 100)) / 10;
                let single = number - (hundred * 100) - (ten * 10);
                self.memory[self.i as usize] = hundred;
                self.memory[self.i as usize + 1] = ten;
                self.memory[self.i as usize + 2] = single;
            }
            (0xF, _, 0x5, 0x5) => {
                for i in 0..=nibbles.1 {
                    self.memory[(self.i + i as u16) as usize] = self.v[i as usize];
                }
            }
            (0xF, _, 0x6, 0x5) => {
                for i in 0..=nibbles.1 {
                    self.v[i as usize] = self.memory[(self.i + i as u16) as usize];
                }
            }
            (_, _, _, _) => println!("Failed"),
        }
    }
}

fn main() {
    let handle = DeviceSinkBuilder::open_default_sink().expect("open default audio stream");
    let player = Player::connect_new(&handle.mixer());
    let source = SineWave::new(440.0).amplify(0.20);
    player.append(source);
    player.pause();

    let mut game = Emulator::new();
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        panic!("Usage: chip8 <filename>")
    }
    game.load_rom(&args[1]);

    let opts = WindowOptions {
        scale: Scale::X8,
        ..WindowOptions::default()
    };
    let mut window: Window =
        Window::new("Chip8 Emulator", BUFFER_WIDTH, BUFFER_HEIGHT, opts).unwrap();
    window.set_target_fps(60);
    let mut buffer = [0u32; 2048];

    window
        .update_with_buffer(&buffer, BUFFER_WIDTH, BUFFER_HEIGHT)
        .unwrap();
    while window.is_open() && !window.is_key_down(Key::Escape) {
        game.keypad[0x0] = window.is_key_down(Key::X);
        game.keypad[0x1] = window.is_key_down(Key::Key1);
        game.keypad[0x2] = window.is_key_down(Key::Key2);
        game.keypad[0x3] = window.is_key_down(Key::Key3);
        game.keypad[0x4] = window.is_key_down(Key::Q);
        game.keypad[0x5] = window.is_key_down(Key::W);
        game.keypad[0x6] = window.is_key_down(Key::E);
        game.keypad[0x7] = window.is_key_down(Key::A);
        game.keypad[0x8] = window.is_key_down(Key::S);
        game.keypad[0x9] = window.is_key_down(Key::D);
        game.keypad[0xA] = window.is_key_down(Key::Z);
        game.keypad[0xB] = window.is_key_down(Key::C);
        game.keypad[0xC] = window.is_key_down(Key::Key4);
        game.keypad[0xD] = window.is_key_down(Key::R);
        game.keypad[0xE] = window.is_key_down(Key::F);
        game.keypad[0xF] = window.is_key_down(Key::V);

        for _ in 0..9 {
            game.cycle();
        }

        if game.delay_timer > 0 {
            game.delay_timer -= 1;
        }

        if game.sound_timer > 0 {
            player.play();
            game.sound_timer -= 1;
        } else {
            player.pause();
        }

        for i in 0..2048 {
            if game.display[i] {
                buffer[i] = 0xFFFFFF;
            } else {
                buffer[i] = 0x000000;
            }
        }

        window
            .update_with_buffer(&buffer, BUFFER_WIDTH, BUFFER_HEIGHT)
            .unwrap();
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
