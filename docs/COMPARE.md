# Raftaar aur memory: C, Rust, Go, Python ke saath

MacBook M1 (8 GB), 29 December 2026. Har program teen baar chalaya, sabse tez samay aur sabse zyada memory li. Chalane ka tareeka: `python3 bench/run.py`.

| Kaam | Bhasha | Second | Memory MB |
|---|---|---|---|
| primes (2 crore tak) | Pranish | 0.06 | 22.6 |
| | C | 0.07 | 20.5 |
| | Rust | 0.07 | 20.6 |
| | Go | 0.06 | 23.6 |
| | Python | 4.24 | 33.7 |
| chains (sirf hisaab) | Pranish | 0.60 | 1.4 |
| | C | 0.44 | 1.3 |
| | Rust | 0.66 | 1.5 |
| | Go | 0.61 | 4.0 |
| | Python | 43.13 | 14.7 |
| objects (20 lakh cheezein banana aur chhodna) | Pranish | 0.13 | 2.4 |
| | C | 0.14 | 1.7 |
| | Rust | 0.07 | 2.3 |
| | Go | 0.13 | 10.4 |
| | Python | 0.62 | 18.3 |
| words (map me ginti) | Pranish | 0.20 | 8.0 |
| | C | 0.13 | 4.1 |
| | Rust | 0.14 | 6.7 |
| | Go | 0.15 | 12.3 |
| | Python | 0.44 | 20.2 |

## Seedhi baat

- Raftaar C, Rust aur Go ke aas-paas hai. Python se 2 se 70 guna tez.
- Memory C aur Rust ke kareeb, Go se kam. Garbage collector nahi hai.
- Pranish har jod aur guna me overflow jaanchta hai; isliye chains me C se dheema hai. Rust ko bhi yahi jaanch chalu karke chalaya gaya. C aur Go jaanch nahi karte.
- Kahan peeche hai: objects me Rust se lagbhag 2 guna dheema, words (text wale map) me C aur Rust se 1.4 se 1.5 guna dheema. Ye agla sudhaar hai.
- Ye sirf 4 chhote program aur ek computer hai. "Sabse tez" ka saboot nahi.
