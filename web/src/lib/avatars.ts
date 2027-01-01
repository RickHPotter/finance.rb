export interface AvatarTab {
  key: string;
  labelEn: string;
  labelPt: string;
  files: readonly string[];
}

export const DEFAULT_AVATAR = "people/1.png";

export const AVATAR_TABS: readonly AvatarTab[] = [
  {
    key: "people",
    labelEn: "People 1",
    labelPt: "Pessoas 1",
    files: ["1.png", "10.png", "11.png", "12.png", "13.png", "14.png", "15.png", "16.png", "19.png", "2.png", "20.png", "21.png", "22.png", "23.png", "24.png", "26.png", "27.png", "28.png", "29.png", "3.png", "30.png", "31.png", "32.png", "33.png", "4.png", "5.png", "6.png", "7.png", "8.png", "9.png"],
  },
  {
    key: "people_2",
    labelEn: "People 2",
    labelPt: "Pessoas 2",
    files: ["17.png", "30.png", "31.png", "32.png", "33.png", "34.png", "35.png", "36.png", "37.png", "38.png", "39.png", "40.png", "41.png", "42.png", "43.png", "44.png", "45.png", "46.png", "47.png", "48.png", "49.png", "50.png", "51.png", "52.png", "53.png", "54.png", "55.png", "56.png", "57.png", "58.png", "59.png", "60.png", "61.png", "62.png", "63.png", "64.png", "65.png", "66.png", "67.png", "68.png", "69.png", "70.png", "71.png", "artist.png", "ballerina.png", "chef.png", "detective.png", "doctor.png", "gardener.png", "lawyer.png", "model.png", "police.png", "rapper.png", "reporter.png", "scientist.png", "singer.png", "student.png"],
  },
  {
    key: "dogs",
    labelEn: "Dogs",
    labelPt: "Cachorros",
    files: ["1.png", "10.png", "11.png", "12.png", "13.png", "14.png", "15.png", "16.png", "17.png", "18.png", "19.png", "2.png", "20.png", "21.png", "22.png", "23.png", "24.png", "25.png", "26.png", "27.png", "28.png", "29.png", "3.png", "30.png", "32.png", "33.png", "34.png", "35.png", "36.png", "37.png", "38.png", "39.png", "4.png", "40.png", "5.png", "6.png", "7.png", "8.png", "9.png"],
  },
  {
    key: "cats",
    labelEn: "Cats",
    labelPt: "Gatos",
    files: ["animal (1).png", "animal (10).png", "animal (11).png", "animal (12).png", "animal (13).png", "animal (14).png", "animal (15).png", "animal (2).png", "animal (3).png", "animal (4).png", "animal (5).png", "animal (6).png", "animal (7).png", "animal (8).png", "animal (9).png", "animal.png", "black (1).png", "black (2).png", "black (3).png", "black.png"],
  },
  {
    key: "animals",
    labelEn: "Animals",
    labelPt: "Animais",
    files: ["angler.png", "bat.png", "black-cat.png", "black.png", "butterfly.png", "clown-fish.png", "crab.png", "deer.png", "dolphin.png", "duck.png", "fox.png", "frog.png", "hummingbird.png", "jellyfish.png", "manta-ray.png", "octopus.png", "penguin.png", "reindeer.png", "seahorse.png", "shark.png", "shell.png", "shrimp.png", "squirrel.png", "starfish.png", "turtle.png", "whale.png"],
  },
  {
    key: "entities",
    labelEn: "Entities",
    labelPt: "Entidades",
    files: ["alien.png", "angel.png", "angel_2.png", "astronaut.png", "comet.png", "flower.png", "gaia.png", "ghost.png", "grim-reaper.png", "human.png", "mars.png", "moon.png", "mummy.png", "piggy-bank.png", "rainbow.png", "safe-box.png", "santa.png", "skeleton.png", "snowflake.png", "snowman.png", "stormy.png", "sun.png", "tornado.png", "vampire.png", "venus.png", "werewolf.png", "witch-hat.png"],
  },
  {
    key: "countries",
    labelEn: "Countries",
    labelPt: "Pa\u00edses",
    files: ["angola.png", "argentina.png", "belgium.png", "brazil.png", "canada.png", "china.png", "colombia.png", "finland.png", "france.png", "germany.png", "israel.png", "italy.png", "jamaica.png", "japan.png", "norway.png", "poland.png", "russia.png", "south-africa.png", "south-korea.png", "spain.png", "ukraine.png", "united-kingdom.png", "united-states.png", "uruguay.png"],
  },
];
