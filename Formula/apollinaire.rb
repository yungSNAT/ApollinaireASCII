class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.16.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.16.0/apollinaire-v0.16.0-aarch64-apple-darwin.tar.gz"
      sha256 "8772abd264a32cb539ecb881f27be391a6904900498d522ec3803218e7ccc9f4"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.16.0/apollinaire-v0.16.0-x86_64-apple-darwin.tar.gz"
      sha256 "f9937eb5a939175c72c4f22c904f6a30fbc77b64b530bd965d54b5f28c8af1d9"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.16.0/apollinaire-v0.16.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "d05a4d21122e596f3f988783542961e7a0afadee75a26bc5c9e2879d2dc5557a"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.16.0/apollinaire-v0.16.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "6489a0eb75a871eed43546392735958fe24405f0a43723ef65b399f1abda8d1e"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
