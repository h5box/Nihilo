# Many cars

`nihilo sim` plays one car, hardly faster than it walks. `many.c` lets a thousand walk in half a minute: the program of the car
(`../car/fw/main.c`) and the models of table, motor, disc and fork (`../car/packages/my`) run as they stand; what lies between them, two windings, the
shafts, the gyro and a child's fingers, is reckoned there. It leaves out the circuit and the time that the chip itself takes.

    cargo test --release -p nihilo-native --test turtle_cars                        # 200 cars for each of five programs
    NIHILO_CARS=15000 cargo test --release -p nihilo-native --test turtle_cars      # a quarter of an hour

It was written on 2 January 2027 for a fault that one car in sixty squares has: a wheel that stops at the very edge of a slot and then turns back lost that edge, and the
car stopped with "lost count of a wheel" though nothing was wrong. Before the repair 2 to 8 of 200 cars stopped so in each of the five programs, since then none of more than 60 000.
